use std::{cell::RefCell, collections::HashMap, rc::Rc};

use futures::{StreamExt, select};
use gtk4::{
	Box, Label,
	gdk::Monitor,
	glib::{self, ControlFlow, clone},
	prelude::*,
};
use log::error;
use tokio::sync::OnceCell;

use super::system_bus;
use crate::{
	MainWindow,
	state::{Classes, Prop},
};

mod logitech;
mod upower;

use upower::{
	DeviceProxy, PowerProfilesProxy,
	device::{State as UPowerState, WarningLevel},
	power_profiles::PerformanceDegradationReason,
};

static BATTERY: OnceCell<DeviceProxy> = OnceCell::const_new();
static POWER_PROFILES: OnceCell<PowerProfilesProxy> = OnceCell::const_new();

struct State {
	warning: Prop<Label, Option<String>>,
	main_text: Prop<Label, str>,
	main_classes: Classes,
	time_text: Prop<Label, str>,
	time_visible: Prop<Label, bool>,
	health: Prop<Label, str>,
}

pub struct Module {
	state: Rc<State>,
	logitech: Rc<RefCell<LogitechState>>,
}

#[derive(Default)]
struct LogitechState {
	devices: HashMap<logitech::Id, Rc<logitech::Device>>,
	monitors: HashMap<Box, HashMap<logitech::Id, Label>>,
}

impl Module {
	pub fn new() -> Self {
		let state = Rc::new(State {
			warning: Prop::new(|w, warning| {
				w.set_tooltip_text(warning.as_deref());
				w.set_visible(warning.is_some());
			}),
			main_text: Prop::default(),
			main_classes: Classes::default(),
			time_text: Prop::default(),
			time_visible: Prop::new(|w, visible| {
				w.set_visible(*visible);
			}),
			health: Prop::default(),
		});

		// update every 15 seconds (upower refresh its data every 30 seconds)
		glib::timeout_add_seconds_local(
			15,
			clone!(
				#[strong]
				state,
				move || {
					let state = Rc::clone(&state);
					glib::spawn_future_local(async move { update(&state).await });
					ControlFlow::Continue
				}
			),
		);
		// update at startup and when some events are sent
		glib::spawn_future_local(clone!(
			#[strong]
			state,
			async move {
				update(&state).await;
				update_warn(&state).await;
				if let Some(battery) = battery().await
					&& let Some(power_profiles) = power_profiles().await
				{
					let mut state_events = battery.receive_state_changed().await.fuse();
					let mut time_to_empty_events =
						battery.receive_time_to_empty_changed().await.fuse();
					let mut time_to_full_events =
						battery.receive_time_to_full_changed().await.fuse();
					let mut performance_degraded_events = power_profiles
						.receive_performance_degraded_changed()
						.await
						.fuse();

					// this will lead to extra (and useless) updates, but i guess
					// it should be ok
					loop {
						select! {
							_ = state_events.next() => update(&state).await,
							_ = time_to_empty_events.next() => update(&state).await,
							_ = time_to_full_events.next() => update(&state).await,
							_ = performance_degraded_events.next() => update_warn(&state).await,
						}
					}
				}
			}
		));

		let logitech: Rc<RefCell<LogitechState>> = Rc::default();
		glib::spawn_future_local(logitech::watch(Rc::clone(&logitech)));

		Self { state, logitech }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		self.state.warning.add(&main.power_warning);
		self.state.main_text.add(&main.battery_percentage);
		self.state.main_classes.add_widget(&main.battery_percentage);
		self.state.time_text.add(&main.battery_time_to);
		self.state.time_visible.add(&main.battery_time_to);
		self.state.health.add(&main.battery_health);

		let mut logitech = self.logitech.borrow_mut();
		let devices = logitech
			.devices
			.iter()
			.map(|(id, device)| (id.clone(), logitech::widget_for_device(device)))
			.collect();
		logitech.monitors.insert(main.battery.clone(), devices);
	}

	fn remove_monitor(&self, main: &MainWindow) {
		self.logitech.borrow_mut().monitors.remove(&main.battery);
	}
}

async fn battery() -> Option<&'static DeviceProxy<'static>> {
	let bus = system_bus().await?;
	match BATTERY
		.get_or_try_init(|| DeviceProxy::new(bus, "/org/freedesktop/UPower/devices/battery_BAT0"))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't get UPower battery: {e:?}");
			None
		}
	}
}

async fn power_profiles() -> Option<&'static PowerProfilesProxy<'static>> {
	let bus = system_bus().await?;
	match POWER_PROFILES
		.get_or_try_init(|| PowerProfilesProxy::new(bus))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't get UPower profiles: {e:?}");
			None
		}
	}
}

async fn update(state: &State) {
	if let Some(battery) = battery().await
		&& let Err(e) = try_update(state, battery).await
	{
		error!("Error updating battery module: {e:?}");
	}
}

async fn try_update(state: &State, battery: &DeviceProxy<'_>) -> anyhow::Result<()> {
	state
		.health
		.set(format!("󰣐  {:.0}%", battery.capacity().await?));

	let charge = battery.percentage().await?;
	let (icon, class, time) = match battery.state().await? {
		UPowerState::Charging => ("󰂄", "charging", Some(battery.time_to_full().await?)),
		UPowerState::Discharging => (
			battery_level_icon(charge),
			"discharging",
			Some(battery.time_to_empty().await?),
		),
		UPowerState::Empty => ("󰂃", "empty", None),
		UPowerState::FullyCharged => ("", "full", None),
		UPowerState::PendingCharge | UPowerState::PendingDischarge => ("", "pending", None),
		UPowerState::Unknown => ("?", "", None),
	};

	let mut classes = Vec::new();
	classes.push(class);
	let warn_level = battery.warning_level().await?;
	match warn_level {
		WarningLevel::Low => classes.push("warning"),
		WarningLevel::Critical => classes.push("critical"),
		_ => (),
	}
	state.main_classes.set(classes);

	state.main_text.set(format!("{icon}  {charge:.0}%"));

	if let Some(seconds) = time
		&& seconds != 0
	{
		let minutes = seconds / 60;
		let (hours, minutes) = (minutes / 60, minutes % 60);

		if hours == 0 {
			state.time_text.set(format!("󰅐  {minutes}min"));
		} else {
			state.time_text.set(format!("󰅐  {hours}h {minutes}min"));
		}

		state.time_visible.set(true);
	} else {
		state.time_visible.set(false);
	}

	Ok(())
}

fn battery_level_icon(charge: f64) -> &'static str {
	#[allow(
		clippy::cast_possible_truncation,
		clippy::cast_sign_loss,
		reason = "value is between 0 and 10"
	)]
	let index = (charge / 10.).round() as usize;
	["󰂎", "󰁺", "󰁻", "󰁼", "󰁽", "󰁾", "󰁿", "󰂀", "󰂁", "󰂂", "󰁹"][index]
}

async fn update_warn(state: &State) {
	let Some(power_profiles) = power_profiles().await else {
		return;
	};

	let warning = match power_profiles.performance_degraded().await {
		Ok(PerformanceDegradationReason::None) => None,
		Ok(PerformanceDegradationReason::LapDetected) => Some("Lap detected"),
		Ok(PerformanceDegradationReason::HighOperatingTemperature) => Some("High temperature"),
		Ok(PerformanceDegradationReason::Unknown) => Some("Unknown (fix code !)"),
		Err(e) => {
			error!("Error while getting performance degradation reason: {e:?}");
			return;
		}
	};
	state.warning.set(warning.map(ToOwned::to_owned));
}
