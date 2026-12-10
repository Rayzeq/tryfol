use crate::MainWindow;

mod battery;

pub fn init(main: &MainWindow) {
	battery::init(main);
}
