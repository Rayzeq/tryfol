use std::{rc::Rc, time::Duration};

use gtk4::{
	MenuButton,
	gdk::Monitor,
	glib::{self, ControlFlow, clone},
};
use jiff::ZonedDateTime;

use crate::{MainWindow, state::Prop};

pub struct Module {
	text: Rc<Prop<MenuButton, str>>,
}

impl Module {
	pub fn new() -> Self {
		let text = Rc::new(Prop::default());

		glib::timeout_add_local(
			Duration::from_secs(1),
			clone!(
				#[strong]
				text,
				move || {
					let time = ZonedDateTime::now()
						.strftime("%d %b %Y %T")
						.to_string()
						.to_lowercase();
					text.set(time);
					ControlFlow::Continue
				}
			),
		);

		Self { text }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.text.add(&main.clock);
	}

	fn remove_monitor(&self, _main: &MainWindow) {}
}
