macro_rules! state {
	($name:ident, $($(#[$($attr:ident),*])? $prop:ident : $type:ty),*) => {
		::gtk4::glib::wrapper! {
			pub struct $name(ObjectSubclass<__imp::$name>);
		}

		impl $name {
			pub fn new() -> Self {
				::gtk4::glib::Object::builder().build()
			}
		}

		impl ::std::default::Default for $name {
			fn default() -> Self {
				Self::new()
			}
		}

		#[doc(hidden)]
		mod __imp {
			use gtk4::{
				glib::{self, Object, Properties},
				subclass::prelude::*,
				prelude::ObjectExt,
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
				const NAME: &'static str = {
					const RAW: &[u8] = concat!(module_path!(), "_", stringify!($name)).as_bytes();
					const LEN: usize = RAW.len();
					const BUF: [u8; LEN] = {
						let mut out = [b'_'; LEN];
						let mut i = 0;
						while i < LEN {
							let b = RAW[i];
							// Keep valid GType characters; replace ':' and anything else with '_'
							if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
								out[i] = b;
							}
							i += 1;
						}
						out
					};
					match std::str::from_utf8(&BUF) {
						Ok(s) => s,
						Err(_) => unreachable!(),
					}
				};
				type Type = super::$name;
				type ParentType = Object;
			}

			#[glib::derived_properties]
			impl ObjectImpl for $name {}
		}
	};
}
