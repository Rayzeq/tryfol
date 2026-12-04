use std::{path::Path, sync::LazyLock, time::Duration};

use gtk::{
	Label,
	glib::{self, ControlFlow},
	prelude::*,
};
use gtk4 as gtk;
use log::error;

use crate::{
	MainWindow,
	backend::battery::{self, Status},
};

static BATTERY_PATH: LazyLock<&'static Path> =
	LazyLock::new(|| Path::new("/sys/class/power_supply/BAT0"));

pub fn init(main: &MainWindow) {
	let percentage = main.battery_percentage.clone();
	let time_to = main.battery_time_to.clone();
	let health = main.battery_health.clone();
	update(&percentage, &health, &time_to);
	glib::timeout_add_local(Duration::from_secs(2), move || {
		update(&percentage, &health, &time_to);
		ControlFlow::Continue
	});
}

fn update(percentage: &Label, health: &Label, time_to: &Label) {
	if let Err(e) = try_update(percentage, health, time_to) {
		error!("Error updating battery module: {e}");
	}
}

fn try_update(
	percentage_label: &Label,
	health_label: &Label,
	time_to_label: &Label,
) -> anyhow::Result<()> {
	let reader = battery::Reader::new(*BATTERY_PATH);

	let capacity = reader.capacity()?;
	let energy_full = reader.energy_full()?;
	// present_rate is 0 for some seconds after the AC has been plugged
	let present_rate = reader.power_now()?;
	let voltage = reader.voltage_now()? / 1000;

	let remaining_capacity = reader.energy_now()? / voltage;
	let present_rate = present_rate / voltage;
	let last_capacity = energy_full / voltage;
	let health = f64::from(energy_full * 100) / f64::from(reader.energy_full_design()?);

	let (icon, class, seconds) = match reader.status()? {
		#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
		Status::Discharging => {
			let icon = ["󰂎", "󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"]
				[(f64::from(capacity) / 10.).round() as usize];
			let seconds = (3600 * remaining_capacity).checked_div(present_rate);
			(icon, "discharging", seconds)
		}
		Status::Charging => {
			let seconds = (3600 * (last_capacity - remaining_capacity)).checked_div(present_rate);
			("󰂄", "charging", seconds)
		}
		Status::Full => ("", "full", None),
		Status::NotCharging => ("", "not-charging", None),
		Status::Unknown => ("?", "", None),
	};

	percentage_label.set_css_classes(&[]);
	percentage_label.add_css_class(class);
	if capacity <= 5 {
		percentage_label.add_css_class("critical");
	} else if capacity <= 15 {
		percentage_label.add_css_class("warning");
	}

	percentage_label.set_text(&format!("{icon}  {capacity}%"));
	health_label.set_text(&format!("󰣐  {health:.0}%"));
	if let Some(seconds) = seconds {
		let minutes = seconds / 60;
		let (hours, minutes) = (minutes / 60, minutes % 60);

		if hours == 0 {
			time_to_label.set_text(&format!("󰅐  {minutes}min"));
		} else {
			time_to_label.set_text(&format!("󰅐  {hours}h {minutes}min"));
		}

		time_to_label.set_visible(true);
	} else {
		time_to_label.set_visible(false);
	}

	Ok(())
}
