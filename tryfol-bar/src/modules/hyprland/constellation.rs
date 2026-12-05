use gtk4::{
	Accessible, Buildable, ConstraintTarget, Widget,
	glib::{self, Object, SignalHandlerId, object::ObjectExt},
};

glib::wrapper! {
	pub struct Constellation(ObjectSubclass<imp::Constellation>)
		@extends Widget,
		@implements Accessible, Buildable, ConstraintTarget;
}

impl Constellation {
	pub fn new() -> Self {
		Object::builder().build()
	}

	pub fn connect_clicked<F: Fn(&Self) + 'static>(&self, f: F) -> SignalHandlerId {
		self.connect_local("clicked", false, move |values| {
			let obj = values[0]
				.get::<Self>()
				.expect("the first argument of a callback should be self");
			f(&obj);
			None
		})
	}
}

mod imp {
	use std::{cell::Cell, f64::consts::PI, sync::OnceLock};

	use gtk4::{
		EventControllerMotion, EventSequenceState, GestureClick, Orientation, SizeRequestMode,
		StateFlags, Widget,
		glib::{self, Properties, subclass::Signal},
		graphene,
		prelude::*,
		subclass::prelude::*,
	};

	#[derive(Properties, Default)]
	#[properties(wrapper_type = super::Constellation)]
	#[allow(missing_debug_implementations, reason = "this type isn't public")]
	pub struct Constellation {
		#[property(get, set = Self::set_point_count, default = 0)]
		pub point_count: Cell<u32>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Constellation {
		const NAME: &'static str = "TryfolConstellation";
		type Type = super::Constellation;
		type ParentType = Widget;

		fn class_init(klass: &mut Self::Class) {
			klass.set_css_name("constellation");
		}
	}

	#[glib::derived_properties]
	impl ObjectImpl for Constellation {
		fn constructed(&self) {
			self.parent_constructed();
			let obj = self.obj();

			let gesture = GestureClick::new();
			gesture.connect_released(glib::clone!(
				#[weak]
				obj,
				move |gesture, _n_press, x, y| {
					if x >= 0.0
						&& y >= 0.0
						&& x <= f64::from(obj.width())
						&& y <= f64::from(obj.height())
					{
						gesture.set_state(EventSequenceState::Claimed);
						obj.emit_by_name::<()>("clicked", &[]);
					}
				}
			));
			obj.add_controller(gesture);

			let motion = EventControllerMotion::new();
			motion.connect_enter(glib::clone!(
				#[weak]
				obj,
				move |_, _, _| {
					obj.set_state_flags(StateFlags::PRELIGHT, false);
				}
			));
			motion.connect_leave(glib::clone!(
				#[weak]
				obj,
				move |_| {
					obj.unset_state_flags(StateFlags::PRELIGHT);
				}
			));
			obj.add_controller(motion);
		}

		fn signals() -> &'static [Signal] {
			static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
			SIGNALS.get_or_init(|| vec![Signal::builder("clicked").build()])
		}
	}

	impl WidgetImpl for Constellation {
		fn request_mode(&self) -> SizeRequestMode {
			SizeRequestMode::WidthForHeight
		}

		fn measure(&self, orientation: Orientation, for_size: i32) -> (i32, i32, i32, i32) {
			const MIN_SIZE: i32 = 16;
			const DEFAULT_SIZE: i32 = 24;
			match orientation {
				Orientation::Vertical => (MIN_SIZE, DEFAULT_SIZE, -1, -1),
				Orientation::Horizontal => {
					let size = if for_size > 0 { for_size } else { DEFAULT_SIZE };
					(size, size, -1, -1)
				}
				_ => (0, 0, -1, -1),
			}
		}

		fn snapshot(&self, snapshot: &gtk4::Snapshot) {
			let obj = self.obj();
			let count = self.point_count.get();
			if count == 0 {
				return;
			}

			let width = f64::from(obj.width());
			let height = f64::from(obj.height());
			if width <= 0.0 || height <= 0.0 {
				return;
			}

			#[allow(
				clippy::cast_possible_truncation,
				reason = "values will be low and we don't have a choice"
			)]
			let rect = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
			let context = snapshot.append_cairo(&rect);

			let center_x = width / 2.0;
			let center_y = height / 2.0;
			let radius = height * 0.45;
			let dot_radius = 1.5;

			let color = obj.color();
			context.set_source_rgba(
				f64::from(color.red()),
				f64::from(color.green()),
				f64::from(color.blue()),
				f64::from(color.alpha()),
			);

			for i in 0..count {
				let (point_x, point_y) = get_dot_pos(i, count, radius);
				context.arc(
					center_x + point_x,
					center_y + point_y,
					dot_radius,
					0.0,
					2.0 * PI,
				);
				let _ = context.fill();
			}
		}
	}

	impl Constellation {
		fn set_point_count(&self, count: u32) {
			if self.point_count.get() != count {
				self.point_count.set(count);
				self.obj().queue_draw();
			}
		}
	}

	fn get_dot_pos(index: u32, count: u32, radius: f64) -> (f64, f64) {
		match count {
			1 => (0.0, 0.0),
			2 => {
				let x = if index == 0 { -radius } else { radius } * 0.5;
				(x, 0.0)
			}
			3 => {
				let angle = f64::from(index) * 2.0 * PI / 3.0 - PI / 2.0;
				(angle.cos() * radius * 0.5, angle.sin() * radius * 0.5)
			}
			4 => {
				let angle = f64::from(index) * PI / 2.0;
				(angle.cos() * radius * 0.5, angle.sin() * radius * 0.5)
			}
			_ => {
				if index == 0 {
					(0.0, 0.0)
				} else {
					let angle = f64::from(index) * 2.0 * PI / f64::from(count - 1) - PI / 2.0;
					(angle.cos() * radius * 0.6, angle.sin() * radius * 0.6)
				}
			}
		}
	}
}
