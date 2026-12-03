use std::time::Duration;

use chrono::{Local, Locale};
use gtk::{
	Calendar, Popover,
	glib::{self, ControlFlow, DateTime},
	prelude::*,
};
use gtk4 as gtk;
use log::error;

use crate::MainWindow;

pub fn init(main: &MainWindow) {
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

	main.clock_label.set_text(&get_time());
	let label = main.clock_label.clone();
	glib::timeout_add_local(Duration::from_secs(1), move || {
		label.set_text(&get_time());
		ControlFlow::Continue
	});
}

fn get_time() -> String {
	Local::now()
		.format_localized("%d %b %Y %T", Locale::fr_FR)
		.to_string()
}
