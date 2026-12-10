type Box4 = [u32; 4];

/// Urutan baca. Halaman dua kolom dibaca per kolom; RTL mulai dari kanan.
pub(crate) fn order(mut boxes: Vec<Box4>, rtl: bool) -> Vec<Box4> {
    let left_edge = boxes.iter().map(|b| b[0]).min().unwrap_or(0);
    let right_edge = boxes.iter().map(|b| b[2]).max().unwrap_or(0);
    let mid = (left_edge + right_edge) / 2;
    let slack = right_edge.saturating_sub(left_edge) / 20;
    let is_left = |b: &Box4| b[2] <= mid + slack;
    let is_right = |b: &Box4| b[0] >= mid.saturating_sub(slack);

    let lefts = boxes.iter().filter(|b| is_left(b)).count();
    let rights = boxes.iter().filter(|b| is_right(b)).count();
    let spans = boxes.len().saturating_sub(lefts + rights);
    if lefts < 3 || rights < 3 || spans > lefts + rights {
        rows(&mut boxes, rtl);
        return boxes;
    }

    boxes.sort_by_key(|b| b[1]);
    let mut out = Vec::with_capacity(boxes.len());
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for b in boxes {
        if is_left(&b) {
            left.push(b);
        } else if is_right(&b) {
            right.push(b);
        } else {
            flush(&mut out, &mut left, &mut right, rtl);
            out.push(b);
        }
    }
    flush(&mut out, &mut left, &mut right, rtl);
    out
}

fn flush(out: &mut Vec<Box4>, left: &mut Vec<Box4>, right: &mut Vec<Box4>, rtl: bool) {
    let columns = if rtl { [right, left] } else { [left, right] };
    for column in columns {
        rows(column, rtl);
        out.append(column);
    }
}

// Kotak yang pusatnya berselisih kurang dari setengah tinggi dianggap satu baris.
fn rows(boxes: &mut [Box4], rtl: bool) {
    boxes.sort_by_key(|b| b[1] + b[3]);
    let mut start = 0;
    while start < boxes.len() {
        let first = boxes[start];
        let limit = first[1] + first[3] + first[3].saturating_sub(first[1]);
        let count = boxes[start..]
            .iter()
            .take_while(|b| b[1] + b[3] < limit)
            .count();
        let end = start + count.max(1);
        boxes[start..end].sort_by_key(|b| b[0]);
        if rtl {
            boxes[start..end].reverse();
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::order;

    #[test]
    fn reads_right_column_first() {
        let left = [[0, 0, 40, 10], [0, 20, 40, 30], [0, 40, 40, 50]];
        let right = [[60, 0, 100, 10], [60, 20, 100, 30], [60, 40, 100, 50]];
        let boxes = [left, right].concat();
        assert_eq!(order(boxes, true), [right, left].concat());
    }
}
