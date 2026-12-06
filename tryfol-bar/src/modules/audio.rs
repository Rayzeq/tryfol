use std::{borrow::Cow, cell::RefCell, rc::Rc};

use gtk4::{
	Button, EventControllerScroll, EventControllerScrollFlags,
	gdk::Monitor,
	glib::{self, Propagation, clone},
	prelude::*,
};
use libpulse_binding::{
	callbacks::ListResult,
	context::{Context, FlagSet, State, introspect::Introspector, subscribe::InterestMaskSet},
	def::DevicePortType,
	volume::Volume,
};
use libpulse_glib_binding::Mainloop;
use log::error;

use crate::{HasTooltip, MainWindow};

const SOURCE: &str = "@DEFAULT_SOURCE@";
const SINK: &str = "@DEFAULT_SINK@";

pub struct Module {
	context: Rc<RefCell<Option<Context>>>,
	buttons: Rc<RefCell<Vec<(Button, Button)>>>,
}

impl Module {
	pub fn new() -> Self {
		let context = Rc::default();
		let buttons = Rc::default();

		let mainloop = Mainloop::new(None).expect("Mainloop constructor should never fail");
		setup_context(mainloop, &Rc::clone(&context), Rc::clone(&buttons));

		Self { context, buttons }
	}
}

impl super::Module for Module {
	fn add_monitor(&self, _monitor: &Monitor, main: &MainWindow) {
		let context = Rc::clone(&self.context);
		main.audio_input.connect_clicked(move |_| {
			if let Some(context) = &*context.borrow()
				&& context.get_state() == State::Ready
			{
				let mut set = context.introspect();
				context
					.introspect()
					.get_source_info_by_name(SOURCE, move |result| {
						if let ListResult::Item(info) = result {
							set.set_source_mute_by_index(info.index, !info.mute, None);
						}
					});
			}
		});
		let scroll_controller = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
		let context = Rc::clone(&self.context);
		scroll_controller.connect_scroll(move |_, _, dy| {
			if let Some(context) = &*context.borrow()
				&& context.get_state() == State::Ready
			{
				let mut set = context.introspect();
				context
					.introspect()
					.get_source_info_by_name(SOURCE, move |res| {
						if let ListResult::Item(info) = res {
							let mut volume = info.volume;
							#[expect(
								clippy::cast_possible_truncation,
								reason = "only need integer precision"
							)]
							#[expect(clippy::cast_sign_loss, reason = "this is positive")]
							let step =
								Volume((dy.abs() * f64::from(Volume::NORMAL.0) / 100.) as u32);
							if dy < 0. {
								volume.increase(step);
							} else {
								volume.decrease(step);
							}
							set.set_source_volume_by_index(info.index, &volume, None);
						}
					});
			}
			Propagation::Proceed
		});
		main.audio_input.add_controller(scroll_controller);

		let context = Rc::clone(&self.context);
		main.audio_output.connect_clicked(move |_| {
			if let Some(context) = &*context.borrow()
				&& context.get_state() == State::Ready
			{
				let mut set = context.introspect();
				context
					.introspect()
					.get_sink_info_by_name(SINK, move |result| {
						if let ListResult::Item(info) = result {
							set.set_sink_mute_by_index(info.index, !info.mute, None);
						}
					});
			}
		});
		let scroll_controller = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
		let context = Rc::clone(&self.context);
		scroll_controller.connect_scroll(move |_, _, dy| {
			if let Some(context) = &*context.borrow()
				&& context.get_state() == State::Ready
			{
				let mut set = context.introspect();
				context
					.introspect()
					.get_sink_info_by_name(SINK, move |res| {
						if let ListResult::Item(info) = res {
							let mut volume = info.volume;
							#[expect(
								clippy::cast_possible_truncation,
								reason = "only need integer precision"
							)]
							#[expect(clippy::cast_sign_loss, reason = "this is positive")]
							let step =
								Volume((dy.abs() * f64::from(Volume::NORMAL.0) / 100.) as u32);
							if dy < 0. {
								volume.increase(step);
							} else {
								volume.decrease(step);
							}
							set.set_sink_volume_by_index(info.index, &volume, None);
						}
					});
			}
			Propagation::Proceed
		});
		main.audio_output.add_controller(scroll_controller);

		self.buttons
			.borrow_mut()
			.push((main.audio_input.clone(), main.audio_output.clone()));
		if let Some(context) = &*self.context.borrow()
			&& context.get_state() == State::Ready
		{
			update(&context.introspect(), &self.buttons);
		}
	}

	fn remove_monitor(&self, main: &MainWindow) {
		let mut buttons = self.buttons.borrow_mut();
		if let Some(index) = buttons.iter().position(|b| b.0 == main.audio_input) {
			buttons.swap_remove(index);
		}
	}
}

fn setup_context(
	mainloop: Mainloop,
	shared_context: &Rc<RefCell<Option<Context>>>,
	buttons: Rc<RefCell<Vec<(Button, Button)>>>,
) {
	let mut context =
		Context::new(&mainloop, "tryfol").expect("Context constructor should never fail");
	context.set_state_callback(Some(Box::new(clone!(
		#[strong]
		shared_context,
		move || {
			let Some(ref mut context) = *shared_context.borrow_mut() else {
				// we're still running context.connect
				return;
			};
			match context.get_state() {
				State::Ready => (),
				State::Failed | State::Terminated => {
					let mainloop = Mainloop {
						_inner: Rc::clone(&mainloop._inner),
					};
					let shared = Rc::clone(&shared_context);
					let buttons = Rc::clone(&buttons);

					glib::idle_add_local_once(move || {
						if let Some(ref mut old) = *shared.borrow_mut() {
							// remove the callbacks to allow the current context to be dropped
							// note: this MUST be in the idle, because libpulse_binding will drop
							//       the closure even though it's running (yes it's a safety bug)
							old.set_subscribe_callback(None);
							old.set_state_callback(None);
						}

						setup_context(mainloop, &shared, buttons);
					});
					return;
				}
				State::Unconnected
				| State::Connecting
				| State::Authorizing
				| State::SettingName => return,
			}

			let introspect = context.introspect();
			update(&introspect, &buttons);
			let buttons = Rc::clone(&buttons);
			context.set_subscribe_callback(Some(Box::new(move |_, _, _| {
				update(&introspect, &buttons);
			})));
			context.subscribe(
				InterestMaskSet::SINK | InterestMaskSet::SOURCE | InterestMaskSet::SERVER,
				|_| {},
			);
		}
	))));
	if let Err(e) = context.connect(None, FlagSet::NOFAIL, None) {
		error!("Couldn't connect to pulseaudio: {e:?}");
	}
	shared_context.borrow_mut().replace(context);
}

fn update(introspect: &Introspector, buttons: &Rc<RefCell<Vec<(Button, Button)>>>) {
	introspect.get_source_info_by_name(
		SOURCE,
		clone!(
			#[strong]
			buttons,
			move |result| {
				if let ListResult::Item(info) = result {
					let description = info.description.clone().map(Cow::into_owned);
					let icon = info
						.active_port
						.as_ref()
						.map(|p| p.r#type)
						.and_then(port_type_icon)
						.unwrap_or("");
					let bluetooth =
						if info.proplist.get_str("device.bus").as_deref() == Some("bluetooth") {
							"󰂯 "
						} else {
							""
						};
					let percent =
						f64::from(info.volume.avg().0) * 100. / f64::from(Volume::NORMAL.0);
					let label = format!("{bluetooth}{icon} {percent:.0}%");
					for (button, _) in &*buttons.borrow() {
						button.set_better_tooltip(description.clone());
						if info.mute {
							button.set_label("");
							button.add_css_class("muted");
							continue;
						}
						button.set_label(&label);
						button.remove_css_class("muted");
					}
				}
			}
		),
	);
	introspect.get_sink_info_by_name(
		SINK,
		clone!(
			#[strong]
			buttons,
			move |result| {
				if let ListResult::Item(info) = result {
					let description = info.description.clone().map(Cow::into_owned);
					let icon = info
						.active_port
						.as_ref()
						.map(|p| p.r#type)
						.and_then(port_type_icon)
						.unwrap_or("󰕾");
					let bluetooth =
						if info.proplist.get_str("device.bus").as_deref() == Some("bluetooth") {
							" 󰂯"
						} else {
							""
						};
					let percent =
						f64::from(info.volume.avg().0) * 100. / f64::from(Volume::NORMAL.0);
					let label = format!("{percent:.0}% {icon}{bluetooth}");
					for (_, button) in &*buttons.borrow() {
						button.set_better_tooltip(description.clone());
						if info.mute {
							button.set_label("󰖁");
							button.add_css_class("muted");
							continue;
						}
						button.set_label(&label);
						button.remove_css_class("muted");
					}
				}
			}
		),
	);
}

const fn port_type_icon(port_type: DevicePortType) -> Option<&'static str> {
	Some(match port_type {
		DevicePortType::Speaker => "󰕾",
		DevicePortType::Headphones => "󰋋",
		DevicePortType::Mic => "",
		DevicePortType::Headset => "󰋎",
		DevicePortType::HDMI => "󰡁",
		DevicePortType::TV => "",
		DevicePortType::Radio => "󰐹",
		DevicePortType::USB => "󰕓",
		DevicePortType::Bluetooth => "󰂯",
		DevicePortType::Car => "󰞫",
		DevicePortType::Unknown
		| DevicePortType::Aux
		| DevicePortType::Line
		| DevicePortType::Handset
		| DevicePortType::Earpiece
		| DevicePortType::SPDIF
		| DevicePortType::Video
		| DevicePortType::Portable
		| DevicePortType::Handsfree
		| DevicePortType::HiFi
		| DevicePortType::Phone
		| DevicePortType::Network
		| DevicePortType::Analog => return None,
	})
}
