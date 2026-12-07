use crate::MainWindow;

mod battery;
mod brigthness;

pub fn init(main: &MainWindow) {
	battery::init(main);
	brigthness::init(main);
}
