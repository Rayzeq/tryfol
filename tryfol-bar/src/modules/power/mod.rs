use crate::MainWindow;

mod battery;
mod brigthness;
mod darkman;

pub fn init(main: &MainWindow) {
	darkman::init(main);
	battery::init(main);
	brigthness::init(main);
}
