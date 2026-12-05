use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk4::{
	Button, Calendar, Popover,
	gdk::Monitor,
	glib::{self, ControlFlow, DateTime, clone},
	prelude::*,
};
use jiff::ZonedDateTime;
use log::error;

use crate::MainWindow;

pub struct Module {
	buttons: Rc<RefCell<Vec<Button>>>,
}

impl Module {
	pub fn new() -> Self {
		let buttons: Rc<RefCell<Vec<Button>>> = Rc::default();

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
	fn add_monitor(&self, _: &Monitor, main: &MainWindow) {
		let calendar = Calendar::builder().show_week_numbers(true).build();
		let popover = Popover::builder()
			.name("calendar")
			.has_arrow(false)
			.child(&calendar)
			.build();
		popover.set_parent(&main.clock);
		main.clock.connect_clicked(move |_| {
			match DateTime::now_local() {
				Ok(datetime) => calendar.set_date(&datetime),
				Err(e) => error!("Cannot get current date: {e}"),
			}
			popover.popup();
		});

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
