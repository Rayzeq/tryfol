use std::{cell::RefCell, rc::Rc, time::Duration};

use futures::StreamExt;
use gtk4::{Label, prelude::*};
use log::error;
use openlogi_core::device::{
	BatteryInfo, BatteryLevel, BatteryStatus, DeviceKind, prettify_codename,
};
use openlogi_hid::{Enumerator, host::backend, inventory::events::event_channel, watch_hotplug};

use super::{LogitechState, battery_level_icon};
use crate::state::{Classes, Prop};

pub type Id = (String, u8);

pub struct Device {
	text: Prop<Label, str>,
	tooltip: Prop<Label, str>,
	classes: Classes,
}

impl Device {
	fn new() -> Self {
		Self {
			text: Prop::default(),
			tooltip: Prop::new(|w, tooltip| w.set_tooltip_text(Some(tooltip))),
			classes: Classes::default(),
		}
	}
}

pub fn widget_for_device(device: &Device) -> Label {
	let label = Label::builder().css_classes(["right"]).build();
	device.text.add(&label);
	device.tooltip.add(&label);
	device.classes.add_widget(&label);
	label
}

pub async fn watch(state: Rc<RefCell<LogitechState>>) {
	let (notifier, mut events) = event_channel();
	let mut enumerator = Enumerator::with_backend(backend()).with_event_notifier(notifier);
	let mut hotplug = match watch_hotplug() {
		Ok(x) => x,
		Err(e) => {
			error!("Couldn't watch HID hotplug: {e:?}");
			return;
		}
	};

	loop {
		match enumerator.enumerate().await {
			Ok(inventories) => {
				let mut state = state.borrow_mut();
				let mut ids = Vec::new();
				for inventory in inventories {
					let Some(receiver_id) = inventory.receiver.unique_id else {
						continue;
					};
					for device in inventory.paired {
						if !device.online {
							continue;
						}
						let Some(battery) = device.battery else {
							continue;
						};
						ids.push((receiver_id.clone(), device.slot));

						let state_device = if let Some(device) =
							state.devices.get(&(receiver_id.clone(), device.slot))
						{
							device
						} else {
							state
								.devices
								.insert((receiver_id.clone(), device.slot), Rc::new(Device::new()));
							let state_device =
								Rc::clone(&state.devices[&(receiver_id.clone(), device.slot)]);
							for (container, labels) in &mut state.monitors {
								let label = widget_for_device(&state_device);
								container.append(&label);
								labels.insert((receiver_id.clone(), device.slot), label);
							}
							&state.devices[&(receiver_id.clone(), device.slot)]
						};

						update_device(
							state_device,
							device
								.codename
								.as_deref()
								.map_or_else(|| inventory.receiver.name.clone(), prettify_codename),
							device.kind,
							&battery,
						);
					}
				}

				state.devices.retain(|id, _| ids.contains(id));
				for (container, labels) in &mut state.monitors {
					labels.retain(|id, label| {
						let keep = ids.contains(id);
						if !keep {
							container.remove(label);
						}
						keep
					});
				}
			}
			Err(e) => error!("Couldn't list Logitech devices: {e:?}"),
		}

		let retry = enumerator.retry_needed_last_tick();
		tokio::select! {
			() = tokio::time::sleep(Duration::from_secs(2)), if retry => (),
			Some(_) = events.recv() => (),
			Some(_) = hotplug.next() => (),
		}
	}
}

pub fn update_device(device: &Device, name: String, kind: DeviceKind, battery: &BatteryInfo) {
	let charge = battery.percentage.map(f64::from).or(match battery.level {
		BatteryLevel::Critical => Some(5.),
		BatteryLevel::Low => Some(20.),
		BatteryLevel::Good => Some(60.),
		BatteryLevel::Full => Some(100.),
		BatteryLevel::Unknown => None,
	});
	let (icon, class) = match battery.status {
		BatteryStatus::Charging | BatteryStatus::ChargingSlow => ("󰂄", "charging"),
		BatteryStatus::Discharging => (charge.map_or("?", battery_level_icon), "discharging"),
		BatteryStatus::Full => ("", "full"),
		BatteryStatus::Error => ("󰂃", "error"),
		BatteryStatus::Unknown => ("󰂑", "unknown"),
	};
	let device_icon = match kind {
		DeviceKind::Mouse => "󰍽",
		DeviceKind::Keyboard => "󰌌",
		DeviceKind::Headset => "󰋎",
		DeviceKind::Gamepad => "󰊴",
		_ => "?",
	};

	let slow_icon = if matches!(battery.status, BatteryStatus::ChargingSlow) {
		"󱙷 "
	} else {
		""
	};
	let text = battery.percentage.map_or_else(
		|| format!("{device_icon} {slow_icon}{icon}"),
		|percentage| format!("{device_icon} {slow_icon}{icon}  {percentage}%"),
	);
	device.text.set(text);
	device.tooltip.set(name);

	let mut classes = Vec::new();
	classes.push(class);
	if battery.needs_attention() {
		classes.push(if battery.level == BatteryLevel::Critical {
			"critical"
		} else {
			"warning"
		});
	}
	device.classes.set(classes);
}
