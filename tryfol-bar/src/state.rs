use std::{borrow::Borrow, cell::RefCell, collections::HashSet};

use gtk4::{Button, Label, MenuButton, Widget, glib::WeakRef, prelude::*};

struct Targets<W: IsA<Widget>>(RefCell<Vec<WeakRef<W>>>);

impl<W: IsA<Widget>> Targets<W> {
	fn push(&self, widget: &W) {
		self.0.borrow_mut().push(widget.downgrade());
	}

	// returns strong refs, so no `RefCell` borrow is held
	fn live(&self) -> Vec<W> {
		let mut live = Vec::new();
		self.0.borrow_mut().retain(|weak| {
			weak.upgrade().is_some_and(|widget| {
				live.push(widget);
				true
			})
		});
		live
	}
}

// can't derive it because it would also require W: Default
impl<W: IsA<Widget>> Default for Targets<W> {
	fn default() -> Self {
		Self(RefCell::default())
	}
}

pub struct Prop<W, T>
where
	W: IsA<Widget>,
	T: ?Sized + ToOwned,
	T::Owned: Default,
{
	targets: Targets<W>,
	value: RefCell<T::Owned>,
	setter: fn(&W, &T),
}

impl<W, T> Prop<W, T>
where
	W: IsA<Widget>,
	T: ?Sized + ToOwned,
	T::Owned: Default + Borrow<T>,
{
	pub fn new(setter: fn(&W, &T)) -> Self {
		Self {
			targets: Targets::default(),
			value: RefCell::default(),
			setter,
		}
	}

	pub fn add(&self, widget: &impl IsA<W>) {
		let widget: &W = widget.upcast_ref();
		self.targets.push(widget);
		(self.setter)(widget, (*self.value.borrow()).borrow());
	}

	pub fn set(&self, value: T::Owned) {
		for widget in self.targets.live() {
			(self.setter)(&widget, value.borrow());
		}
		*self.value.borrow_mut() = value;
	}
}

impl Default for Prop<Label, str> {
	fn default() -> Self {
		Self {
			targets: Targets::default(),
			value: RefCell::default(),
			setter: Label::set_label,
		}
	}
}

impl Default for Prop<Button, str> {
	fn default() -> Self {
		Self {
			targets: Targets::default(),
			value: RefCell::default(),
			setter: Button::set_label,
		}
	}
}

impl Default for Prop<MenuButton, str> {
	fn default() -> Self {
		Self {
			targets: Targets::default(),
			value: RefCell::default(),
			setter: MenuButton::set_label,
		}
	}
}

/// A set of CSS classes owned by the code.
///
/// Classes it doesn't own (from the UI file, GTK itself, ...) are not touched.
pub struct Classes<W: IsA<Widget> = Widget> {
	targets: Targets<W>,
	current: RefCell<HashSet<&'static str>>,
}

impl<W: IsA<Widget>> Default for Classes<W> {
	fn default() -> Self {
		Self {
			targets: Targets::default(),
			current: RefCell::default(),
		}
	}
}

impl<W: IsA<Widget>> Classes<W> {
	pub fn add_widget(&self, widget: &impl IsA<W>) {
		let widget: &W = widget.upcast_ref();
		self.targets.push(widget);
		let current = self.current.borrow();
		for class in &*current {
			widget.add_css_class(class);
		}
	}

	pub fn set(&self, classes: impl IntoIterator<Item = &'static str>) {
		let new: HashSet<_> = classes.into_iter().collect();
		{
			let old = &*self.current.borrow();
			if *old == new {
				return;
			}
			for widget in self.targets.live() {
				for class in old.iter().filter(|c| !new.contains(**c)) {
					widget.remove_css_class(class);
				}
				for class in &new {
					widget.add_css_class(class);
				}
			}
		}
		self.current.replace(new);
	}
}
