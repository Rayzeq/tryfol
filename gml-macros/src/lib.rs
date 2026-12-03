#![feature(proc_macro_diagnostic)]

use std::{
	collections::{HashMap, VecDeque},
	fs::read_to_string,
	str::FromStr,
};

use proc_macro::{Diagnostic, Level, TokenStream};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
	Expr, Ident, ItemUse, LitStr, PatType, Path, Token, Visibility, braced,
	ext::IdentExt,
	parse::{Parse, ParseStream},
	parse_macro_input,
	punctuated::Punctuated,
};

#[proc_macro]
pub fn import_gml(input: TokenStream) -> TokenStream {
	let input = parse_macro_input!(input as Input);
	let Some(base_path) = input.file.span().local_file() else {
		let message = "Couldn't get current file location";
		Diagnostic::spanned(input.file.span().unwrap(), Level::Error, message).emit();
		return quote! { const _: &str = #message; }.into();
	};
	let base_file_path = input.file.value();
	let file_path = base_path
		.parent()
		.unwrap_or(&base_path)
		.join(&base_file_path);
	let file = match read_to_string(file_path) {
		Ok(x) => x,
		Err(e) => {
			let message = format!("Cannot read file: {e}");
			Diagnostic::spanned(input.file.span().unwrap(), Level::Error, &message).emit();
			return quote! { const _: &str = #message; }.into();
		}
	};

	let input_ui = match TokenStream::from_str(&file) {
		Ok(x) => x,
		Err(e) => {
			let message = format!("{e:?}");
			Diagnostic::new(Level::Error, &message).emit();
			return quote! { const _: &str = #message; }.into();
		}
	};
	let file = parse_macro_input!(input_ui as GmlFile);

	let named_list = match named_list(&file.tree) {
		Ok(x) => x,
		Err(id) => {
			let message = format!("Id {id} is duplicated");
			Diagnostic::new(Level::Error, &message).emit();
			return quote! { const _: &str = #message; }.into();
		}
	};

	let mod_name = quote::format_ident!("__private_{}", input.name.to_string().to_lowercase());
	let imports = &file.imports;
	let vis = input.vis;
	let name = input.name;
	let args = input.args;
	let ids = named_list.keys();
	let ids2 = named_list.keys();
	let ids3 = named_list.keys();
	let types = named_list.values();
	let builder = file.tree.generate_builder();
	TokenStream::from(quote! {
		#[doc(hidden)]
		mod #mod_name {
			use super::*;
			use gtk::prelude::*;
			#(#imports)*

			// force recompilation when the file changes
			const _: &[u8] = include_bytes!(#base_file_path);

			pub struct #name {
				#(pub #ids2: #types),*
			}

			impl #name {
				pub fn new(#args) -> Self {
					#(let #ids;)*
					#builder;

					Self {
						#(#ids3),*
					}
				}
			}
		}

		#vis use #mod_name::#name;
	})
}

struct Input {
	vis: Visibility,
	name: Ident,
	file: LitStr,
	args: Punctuated<PatType, Token![,]>,
}

impl Parse for Input {
	fn parse(input: ParseStream) -> syn::Result<Self> {
		syn::custom_keyword!(from);

		let vis = input.parse()?;
		input.parse::<Token![struct]>()?;
		let name = input.parse()?;
		input.parse::<from>()?;
		let file = input.parse()?;

		let inner;
		braced!(inner in input);

		let args = inner.call(<Punctuated<PatType, Token![,]>>::parse_terminated)?;

		Ok(Self {
			vis,
			name,
			file,
			args,
		})
	}
}

struct GmlFile {
	imports: Vec<ItemUse>,
	tree: Widget,
}

impl Parse for GmlFile {
	fn parse(input: ParseStream) -> syn::Result<Self> {
		let mut imports = Vec::new();
		while input.peek(Token![use]) {
			imports.push(input.parse()?);
		}

		Ok(Self {
			imports,
			tree: input.parse()?,
		})
	}
}

struct Widget {
	name: Path,
	id: Option<Ident>,
	classes: Vec<String>,
	properties: HashMap<Ident, Expr>,
	children: Vec<Child>,
}

enum Child {
	Default(Widget),
	WithSetter { setter: Ident, widget: Widget },
}

impl Parse for Widget {
	fn parse(input: ParseStream) -> syn::Result<Self> {
		let name: Path = input.parse()?;

		let id = if input.peek(Token![#]) {
			input.parse::<Token![#]>()?;
			Some(input.call(Ident::parse_any)?)
		} else {
			None
		};

		let mut classes = Vec::new();
		while input.peek(Token![.]) {
			input.parse::<Token![.]>()?;
			classes.push(
				input
					.call(Ident::parse_any)?
					.to_string()
					.trim_prefix("r#")
					.to_owned(),
			);
		}

		let inner;
		braced!(inner in input);

		let mut properties = HashMap::new();
		let mut children = Vec::new();
		while !inner.is_empty() {
			if inner.peek(Ident) && inner.peek2(Token![:]) {
				let name: Ident = inner.call(Ident::parse_any)?;
				inner.parse::<Token![:]>()?;
				let value: Expr = inner.parse()?;
				properties.insert(name, value);
			} else if inner.peek(Token![@]) {
				inner.parse::<Token![@]>()?;
				let setter: Ident = inner.call(Ident::parse_any)?;
				let child: Self = inner.parse()?;
				children.push(Child::WithSetter {
					setter,
					widget: child,
				});
			} else {
				let child: Self = inner.parse()?;
				children.push(Child::Default(child));
			}
		}

		Ok(Self {
			name,
			id,
			classes,
			properties,
			children,
		})
	}
}

impl Widget {
	fn generate_builder(&self) -> TokenStream2 {
		let name = &self.name;
		let property_names = self.properties.keys();
		let property_values = self.properties.values();

		let named_children: Vec<_> = self
			.children
			.iter()
			.filter_map(|c| {
				if let Child::WithSetter { setter, widget } = c {
					Some((setter, widget))
				} else {
					None
				}
			})
			.collect();
		let named_children_setters = named_children.iter().map(|(setter, _)| setter);
		let named_children_builders = named_children
			.iter()
			.map(|(_, child)| child.generate_builder());

		let children = self.children.iter().filter_map(|c| {
			if let Child::Default(c) = c {
				Some(c.generate_builder())
			} else {
				None
			}
		});

		let css_name = self.id.as_ref().map(|id| {
			let id = id.to_string();
			let id = id.trim_prefix("r#");
			quote! { .name(#id) }
		});
		let classes = if self.classes.is_empty() {
			None
		} else {
			let classes = &self.classes;
			Some(quote! { .css_classes([#(#classes),*]) })
		};
		let save_value = self.id.as_ref().map(|id| quote! { #id = this.clone(); });
		quote! {{
			let this = #name::builder()
				#css_name
				#classes
				#(.#property_names(#property_values))*
				#(.#named_children_setters(&#named_children_builders))*
				.build();

			#(this.append(&#children);)*

			#save_value
			this
		}}
	}
}

fn named_list(tree: &Widget) -> Result<HashMap<&Ident, &Path>, &Ident> {
	let mut result = HashMap::new();

	let mut queue = VecDeque::new();
	queue.push_back(tree);

	while let Some(widget) = queue.pop_front() {
		if let Some(id) = &widget.id {
			if result.contains_key(id) {
				return Err(id);
			}
			result.insert(id, &widget.name);
		}
		for child in &widget.children {
			match child {
				Child::Default(widget) | Child::WithSetter { widget, .. } => {
					queue.push_back(widget);
				}
			}
		}
	}

	Ok(result)
}
