use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use ort::session::Session;

use crate::error::Error;
use crate::model_pack::Pack;
use crate::pipeline::Models;
use crate::{cache, Lang, Page, Scan};

pub enum Event {
    Done {
        key: String,
        lang: Lang,
        page: usize,
        text: Page,
        cached: bool,
    },
    Failed {
        key: String,
        lang: Lang,
        page: usize,
        message: String,
    },
}

struct Want {
    key: String,
    lang: Lang,
    pages: Vec<usize>,
}

pub struct Worker {
    tx: Sender<Want>,
}

impl Worker {
    /// `source` memberi gambar halaman (dari 0), hanya dipanggil bila tidak ada di cache.
    pub fn spawn(
        pack: Pack,
        source: impl FnMut(usize) -> Option<Scan> + Send + 'static,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        thread::spawn(move || run(&pack, &rx, source, &on_event));
        Self { tx }
    }

    /// Mengganti antrean: halaman urut prioritas (yang terlihat dulu). Kosong = batal.
    pub fn want(&self, key: String, lang: Lang, pages: Vec<usize>) {
        let _ = self.tx.send(Want { key, lang, pages });
    }
}

fn run(
    pack: &Pack,
    rx: &Receiver<Want>,
    mut source: impl FnMut(usize) -> Option<Scan>,
    emit: &dyn Fn(Event),
) {
    let dll = pack.dll().to_string_lossy().into_owned();
    let env = ort::init_from(dll.as_str())
        .map_err(Error::model)
        .and_then(|builder| builder.build().map_err(Error::model));
    let mut models = Models::new(|name: &str| -> Result<Session, Error> {
        let env = env.as_ref().map_err(Error::model)?;
        Session::builder(env)
            .map_err(Error::model)?
            .commit_from_file(pack.model(name))
            .map_err(Error::model)
    });
    let mut queue = VecDeque::new();
    let mut doc: Option<(String, Lang)> = None;
    loop {
        let next = if queue.is_empty() {
            match rx.recv() {
                Ok(want) => Some(want),
                Err(_) => return,
            }
        } else {
            rx.try_recv().ok()
        };
        if let Some(want) = next {
            queue = VecDeque::from(want.pages);
            doc = Some((want.key, want.lang));
            continue;
        }
        let (Some(page), Some((key, lang))) = (queue.pop_front(), doc.as_ref()) else {
            continue;
        };
        let result = match cache::get(key, page, *lang) {
            Some(text) => Ok((text, true)),
            None => source(page)
                .ok_or(Error::BadScan)
                .and_then(|scan| models.read(pack, &scan, *lang))
                .map(|text| {
                    if let Err(e) = cache::put(key, page, *lang, &text) {
                        eprintln!("cache OCR: {e}");
                    }
                    (text, false)
                }),
        };
        emit(match result {
            Ok((text, cached)) => Event::Done {
                key: key.clone(),
                lang: *lang,
                page,
                text,
                cached,
            },
            Err(e) => Event::Failed {
                key: key.clone(),
                lang: *lang,
                page,
                message: e.to_string(),
            },
        });
    }
}
