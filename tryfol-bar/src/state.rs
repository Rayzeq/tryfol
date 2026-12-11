macro_rules! state {
	($name:ident, $($(#[$($attr:ident),*])? $prop:ident : $type:ty),*) => {
		mod __inner {
			use std::default::Default;
			use gtk4::{
				glib::{self, Object},
			};

			use super::*;

			glib::wrapper! {
				pub struct $name(ObjectSubclass<imp::$name>);
			}

			impl $name {
				pub fn new() -> Self {
					Object::builder().build()
				}
			}

			impl Default for $name {
				fn default() -> Self {
					Self::new()
				}
			}

			#[doc(hidden)]
			mod imp {
				use gtk4::{
					glib::{self, Object, Properties},
					subclass::prelude::*,
				};

				use super::*;

				#[derive(Properties, Default)]
				#[properties(wrapper_type = super::$name)]
				#[expect(missing_debug_implementations, reason = "this is a private type")]
				pub struct $name {
					$(#[property(get, set $(, $($attr),*)?)] pub $prop: $type),*
				}

				#[glib::object_subclass]
				impl ObjectSubclass for $name {
					const NAME: &'static str = concat!("Tryfol", stringify!($name));
					type Type = super::$name;
					type ParentType = Object;
				}

				#[glib::derived_properties]
				impl ObjectImpl for $name {}
			}
		}

		use __inner::$name;
	};
}
