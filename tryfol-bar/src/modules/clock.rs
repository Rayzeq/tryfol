use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk4::{
	MenuButton,
	gdk::Monitor,
	glib::{self, ControlFlow, clone},
};
use jiff::ZonedDateTime;

use crate::MainWindow;

pub struct Module {
	buttons: Rc<RefCell<Vec<MenuButton>>>,
}

impl Module {
	pub fn new() -> Self {
		let buttons: Rc<RefCell<Vec<MenuButton>>> = Rc::default();

		glib::timeout_add_local(
			Duration::from_secs(1),
			clone!(
				#[strong]
				buttons,
				move || {
					let time = get_time();
					for button in &*buttons.borrow() {
						button.set_label(&time);
					}
					ControlFlow::Continue
				}
			),
		);

		Self { buttons }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		main.clock.set_label(&get_time());
		self.buttons.borrow_mut().push(main.clock.clone());
	}

	fn remove_monitor(&self, main: &MainWindow) {
		let mut buttons = self.buttons.borrow_mut();
		if let Some(index) = buttons.iter().position(|b| *b == main.clock) {
			buttons.swap_remove(index);
		}
	}
}

fn get_time() -> String {
	ZonedDateTime::now()
		.strftime("%d %b %Y %T")
		.to_string()
		.to_lowercase()
}
