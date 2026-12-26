use std::{
	cell::{Cell, RefCell},
	collections::HashMap,
	ffi::OsString,
	fs,
	os::unix::ffi::OsStrExt,
	rc::Rc,
	str::FromStr,
};

use anyhow::Context;
use futures::StreamExt;
use gtk4::{
	EventControllerScroll, Label,
	gdk::{ModifierType, Monitor, prelude::MonitorExt},
	glib::{self, GString, Propagation, clone},
	prelude::*,
};
use log::error;
use tokio::sync::OnceCell;
use tokio_udev::{AsyncMonitorSocket, Device, Enumerator, EventType, MonitorBuilder};
use zbus_systemd::login1::SessionProxy;

use crate::{MainWindow, modules::system_bus};

static SESSION: OnceCell<SessionProxy<'static>> = OnceCell::const_new();

struct Backlight {
	device: Device,
	max_brightness: f64,
	target_brightness: Rc<Cell<Option<u32>>>,
	current_brightness: Rc<Cell<Option<u32>>>,
}

pub struct Module {
	devices: Rc<RefCell<HashMap<String, Backlight>>>,
	labels: Rc<RefCell<HashMap<String, Label>>>,
}

impl Module {
	pub fn new() -> Self {
		let result = try {
			let events = AsyncMonitorSocket::new(
				MonitorBuilder::new()?
					.match_subsystem("backlight")?
					.listen()?,
			)?;
			let mut enumerator = Enumerator::new()?;
			enumerator.match_subsystem("backlight")?;
			let devices: Vec<_> = enumerator.scan_devices()?.collect();

			let mut enumerator = Enumerator::new()?;
			enumerator.match_subsystem("drm")?;
			let ddc_map: HashMap<_, _> = enumerator
				.scan_devices()?
				.filter_map(|device| {
					let name = get_drm_monitor(&device)?;
					let ddc = fs::canonicalize(device.syspath().join("ddc")).ok()?;
					Some((ddc.file_name()?.to_owned(), name))
				})
				.collect();

			(events, devices, ddc_map)
		};
		let (mut events, devices, ddc_map) = match result {
			Ok(x) => x,
			Err(e) => {
				error!("Couldn't initialize udev: {e:?}");
				return Self {
					devices: Rc::default(),
					labels: Rc::default(),
				};
			}
		};

		let devices: Rc<RefCell<HashMap<_, _>>> = Rc::new(RefCell::new(
			devices
				.into_iter()
				.filter_map(|device| {
					get_monitor(&ddc_map, &device).and_then(|monitor| {
						Backlight::new(device).map(|backlight| (monitor, backlight))
					})
				})
				.collect(),
		));
		let labels: Rc<RefCell<HashMap<String, Label>>> = Rc::default();

		glib::spawn_future_local(clone!(
			#[strong]
			devices,
			#[strong]
			labels,
			async move {
				while let Some(event) = events.next().await {
					let event = match event {
						Ok(x) => x,
						Err(e) => {
							error!("Couldn't get udev event: {e:?}");
							continue;
						}
					};

					match event.event_type() {
						EventType::Add => {
							let device = event.device();
							if let Some(monitor) = get_monitor(&ddc_map, &device)
								&& let Some(backlight) = Backlight::new(device)
							{
								if let Some(label) = labels.borrow_mut().get(&monitor) {
									label.set_text(&backlight.format());
									label.set_visible(true);
								}

								devices.borrow_mut().insert(monitor, backlight);
							}
						}
						EventType::Change => {
							let device = event.device();
							if let Some(monitor) = get_monitor(&ddc_map, &device)
								&& let Some(backlight) = devices.borrow_mut().get_mut(&monitor)
								&& let Some(label) = labels.borrow_mut().get(&monitor)
							{
								backlight.device = device;
								label.set_text(&backlight.format());

								// the events have catched up with the writing
								// note: desync still can happen, but it's hard enough to trigger that it's not an issue
								if backlight.target_brightness.get().is_none()
									&& let Ok(brightness) = backlight.read_brightness()
									&& Some(brightness) == backlight.current_brightness.get()
								{
									backlight.current_brightness.set(None);
								}
							}
						}
						EventType::Remove => {
							let device = event.device();
							if let Some(monitor) = get_monitor(&ddc_map, &device) {
								if let Some(label) = labels.borrow_mut().get(&monitor) {
									// this really shouldn't happen, so we use this text as an error
									label.set_text("󰖙  GONE");
								}

								devices.borrow_mut().remove(&monitor);
							}
						}
						EventType::Bind | EventType::Unbind | EventType::Unknown => (),
					}
				}
			}
		));

		Self { devices, labels }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, monitor: &Monitor, main: &MainWindow) {
		let finish_init = |devices: &Rc<RefCell<HashMap<_, Backlight>>>,
		                   labels: &Rc<RefCell<HashMap<_, _>>>,
		                   label: &Label,
		                   controller: &EventControllerScroll,
		                   monitor: GString| {
			labels
				.borrow_mut()
				.insert(monitor.to_string(), label.clone());

			let devices_ref = devices.borrow();
			let device = devices_ref.get(monitor.as_str());
			if let Some(device) = device {
				label.set_text(&device.format());
			} else {
				// if the current monitor doesn't support brightness, hide the module
				// BUT the udev device might appear later
				label.set_visible(false);
			}

			let devices = Rc::clone(devices);
			controller.connect_scroll(move |this, _, dy| {
				let is_ctrl = this
					.current_event_state()
					.contains(ModifierType::CONTROL_MASK);

				let devices = devices.borrow();
				if is_ctrl {
					if let Some(device) = devices.get(monitor.as_str()) {
						device.scroll(dy);
					}
				} else {
					for device in devices.values() {
						device.scroll(dy);
					}
				}
				Propagation::Proceed
			});
		};

		if let Some(monitor) = monitor.connector() {
			finish_init(
				&self.devices,
				&self.labels,
				&main.brightness,
				&main.brightness_scroll_controller,
				monitor,
			);
		} else {
			let signal_id = Rc::new(Cell::new(None));
			let id = monitor.connect_connector_notify(clone!(
				#[weak(rename_to = devices)]
				self.devices,
				#[weak(rename_to = labels)]
				self.labels,
				#[weak(rename_to = label)]
				main.brightness,
				#[weak(rename_to = controller)]
				main.brightness_scroll_controller,
				#[strong]
				signal_id,
				move |monitor| {
					if let Some(name) = monitor.connector() {
						finish_init(&devices, &labels, &label, &controller, name);
						if let Some(id) = signal_id.take() {
							monitor.disconnect(id);
						}
					} else {
						// this really shouldn't happen, so we use this text as an error
						label.set_text("󰖙  UNKN");
					}
				}
			));
			signal_id.set(Some(id));
		}
	}

	fn remove_monitor(&self, main: &MainWindow) {
		self.labels
			.borrow_mut()
			.retain(|_, label| *label != main.brightness);
	}
}

impl Backlight {
	pub fn new(device: Device) -> Option<Self> {
		let max: u32 = match device
			.attribute_value("max_brightness")
			.map(|x| x.to_str().map(FromStr::from_str))
		{
			Some(Some(Ok(x))) => x,
			Some(Some(Err(e))) => {
				error!("Invalid number while parsing max brightness: {e:?}");
				return None;
			}
			Some(None) => {
				error!("Invalid utf8 while parsing max brightness");
				return None;
			}
			None => {
				error!("Missing attribute `max_brightness` on device");
				return None;
			}
		};

		Some(Self {
			device,
			max_brightness: f64::from(max),
			target_brightness: Rc::default(),
			current_brightness: Rc::default(),
		})
	}

	fn brightness(&self) -> anyhow::Result<u32> {
		if let Some(brightness) = self.current_brightness.get() {
			return Ok(brightness);
		}
		self.read_brightness()
	}

	fn read_brightness(&self) -> anyhow::Result<u32> {
		self.device
			.attribute_value("brightness")
			.context("missing attribute `brightness` on device")?
			.to_str()
			.context("invalid utf8 while parsing brightness")?
			.parse()
			.context("invalid number while parsing brightness")
	}

	fn format(&self) -> String {
		let current_brightness = match self.brightness() {
			Ok(x) => f64::from(x),
			Err(e) => {
				error!("Cannot get device brightness: {e:?}");
				return "󰖙  ERR".to_owned();
			}
		};
		let percentage = (current_brightness * 100.) / self.max_brightness;

		format!("󰖙  {percentage:.0}%")
	}

	fn scroll(&self, dy: f64) {
		let current_brightness = match self.target_brightness.get() {
			// if a write operation is running (because we scrolled too fast),
			// use the target rather than reading an out-of-date value
			Some(x) => f64::from(x),
			None => match self.brightness() {
				Ok(x) => f64::from(x),
				Err(e) => {
					error!("Cannot get device brightness: {e:?}");
					return;
				}
			},
		};

		let five_percent = self.max_brightness * 0.05;
		let new_brightness = five_percent.mul_add(-dy, current_brightness);

		// correct the value to always be on a 5% multiple
		#[expect(
			clippy::cast_possible_truncation,
			clippy::cast_sign_loss,
			reason = "clamped to [0, max]"
		)]
		let new_brightness = ((new_brightness / five_percent).round() * five_percent)
			.round()
			.clamp(0., self.max_brightness) as u32;

		let has_target = self.target_brightness.get().is_some();
		// note: everything happens in the main thread here, if there's no await point
		// values can't change while we're not looking
		self.target_brightness.set(Some(new_brightness));
		// there's already a future writing, don't need to start another one
		if has_target {
			return;
		}

		let device = self.device.clone();
		let target_brightness = Rc::clone(&self.target_brightness);
		let current_brightness = Rc::clone(&self.current_brightness);
		glib::spawn_future_local(async move {
			let Some(subsytem) = device.subsystem().and_then(|x| x.to_str()) else {
				error!("Couldn't get subsystem for device: {device:?}");
				return;
			};
			let Some(sysname) = device.sysname().to_str() else {
				error!("Couldn't get sysname for device: {device:?}");
				return;
			};

			let mut new_brightness = target_brightness.get();
			while let Some(new_value) = new_brightness {
				if let Some(session) = session().await
					&& let Err(e) = session
						.set_brightness(subsytem.to_owned(), sysname.to_owned(), new_value)
						.await
				{
					error!("Cannot set device brightness: {e:?}");
				}

				current_brightness.set(Some(new_value));
				// we had an await point, we need to check that the target didn't change
				let new_target = target_brightness.get();
				if new_target == new_brightness {
					// it didn't change, we can remove the target now
					target_brightness.set(None);
				} else {
					new_brightness = new_target;
				}
			}
		});
	}
}

async fn session() -> Option<&'static SessionProxy<'static>> {
	let system_bus = system_bus().await?;
	match SESSION
		.get_or_try_init(|| SessionProxy::new(system_bus, "/org/freedesktop/login1/session/auto"))
		.await
	{
		Ok(x) => Some(x),
		Err(e) => {
			error!("Couldn't connect to the logind session: {e:?}");
			None
		}
	}
}

fn get_monitor(ddc_map: &HashMap<OsString, String>, device: &Device) -> Option<String> {
	let mut current = device.parent();
	while let Some(parent) = current {
		let is_drm = parent.subsystem().is_some_and(|s| s == "drm");
		let is_i2c = parent.subsystem().is_some_and(|s| s == "i2c");

		if is_drm && let Some(monitor) = get_drm_monitor(&parent) {
			return Some(monitor);
		}
		if is_i2c
			&& parent.sysname().as_bytes().starts_with(b"i2c-")
			&& let Some(monitor) = ddc_map.get(parent.sysname())
		{
			return Some(monitor.clone());
		}
		current = parent.parent();
	}
	None
}

fn get_drm_monitor(device: &Device) -> Option<String> {
	// sysname looks like "card0-eDP-1" or "card1-DP-2"
	Some(device.sysname().to_str()?.split_once('-')?.1.to_owned())
}
