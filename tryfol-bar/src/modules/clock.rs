use std::{cell::RefCell, time::Duration};

use gtk4::{
	gdk::Monitor,
	glib::{self, ControlFlow, clone, object::ObjectExt},
};
use jiff::ZonedDateTime;

use crate::MainWindow;

state! {
	State,
	text: RefCell<String>
}

pub struct Module {
	state: State,
}

impl Module {
	pub fn new() -> Self {
		let state = State::new();

		glib::timeout_add_local(
			Duration::from_secs(1),
			clone!(
				#[strong]
				state,
				move || {
					let time = ZonedDateTime::now()
						.strftime("%d %b %Y %T")
						.to_string()
						.to_lowercase();
					state.set_text(time);
					ControlFlow::Continue
				}
			),
		);

		Self { state }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.state
			.bind_property("text", &main.clock, "label")
			.sync_create()
			.build();
	}

	fn remove_monitor(&self, _main: &MainWindow) {}
}
