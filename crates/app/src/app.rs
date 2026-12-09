slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    window.run()
}
