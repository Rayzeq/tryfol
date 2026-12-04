#![feature(proc_macro_diagnostic)]

use std::{
	collections::{HashMap, VecDeque},
	fs::read_to_string,
	str::FromStr,
};

use proc_macro::{Diagnostic, Level, TokenStream};
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use syn::{
	Error, Expr, Ident, ItemUse, LitStr, PatType, Path, Token, Visibility, braced,
	ext::IdentExt,
	parse::{Parse, ParseStream},
	parse_macro_input,
	punctuated::Punctuated,
	spanned::Spanned,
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
	let builder = file.tree.generate_builder(&[], &mut 0);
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
	bindings: Vec<Binding>,
	controllers: Vec<Widget>,
	children: Vec<Child>,
}

struct Binding {
	target: Ident,
	invert: bool,
	source: Path,
	property: Ident,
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
			classes.push(input.call(Ident::parse_any)?.unraw().to_string());
		}

		let inner;
		braced!(inner in input);

		let mut properties = HashMap::new();
		let mut bindings = Vec::new();
		let mut controllers = Vec::new();
		let mut children = Vec::new();
		while !inner.is_empty() {
			if inner.peek(Ident) && inner.peek2(Token![<-]) {
				let target = inner.call(Ident::parse_any)?;
				inner.parse::<Token![<-]>()?;
				let invert = inner.parse::<Option<Token![!]>>()?.is_some();
				inner.parse::<Token![@]>()?;
				let source = inner.parse()?;
				inner.parse::<Token![.]>()?;
				let property = inner.call(Ident::parse_any)?;
				bindings.push(Binding {
					target,
					invert,
					source,
					property,
				});
			} else if inner.peek(Ident) && inner.peek2(Token![:]) {
				let name: Ident = inner.call(Ident::parse_any)?;
				inner.parse::<Token![:]>()?;
				let value: Expr = inner.parse()?;
				properties.insert(name, value);
			} else if inner.peek(Token![@]) {
				inner.parse::<Token![@]>()?;
				let setter: Ident = inner.call(Ident::parse_any)?;
				let child: Self = inner.parse()?;
				if setter == "controller" {
					if child.id.is_some()
						|| !child.classes.is_empty()
						|| !child.bindings.is_empty()
						|| !child.controllers.is_empty()
						|| !child.children.is_empty()
					{
						return Err(Error::new_spanned(
							&child.name,
							"controllers only accept plain properties",
						));
					}
					controllers.push(child);
				} else {
					children.push(Child::WithSetter {
						setter,
						widget: child,
					});
				}
			} else {
				children.push(Child::Default(inner.parse()?));
			}
		}

		Ok(Self {
			name,
			id,
			classes,
			properties,
			bindings,
			controllers,
			children,
		})
	}
}

impl Widget {
	fn generate_builder(
		&self,
		parent_scope: &[(Path, Ident)], // (type name, variable name)
		counter: &mut usize,
	) -> TokenStream2 {
		let name = &self.name;
		let property_names = self.properties.keys();
		let property_values = self.properties.values();

		let mut scope = parent_scope.to_vec();
		let mut declarations = Vec::new();
		let mut controllers = Vec::new();
		for controller in &self.controllers {
			let var = quote::format_ident!("__controller_{}", *counter);
			*counter += 1;
			let controller_builder = controller.generate_builder(parent_scope, counter);
			declarations.push(quote! {
				let #var = #controller_builder;
			});
			scope.push((controller.name.clone(), var.clone()));
			controllers.push(var);
		}

		let mut bindings = Vec::new();
		for binding in &self.bindings {
			let wanted = &binding.source;
			// searching backwards gives the closest one
			let Some((_, source)) = scope.iter().rev().find(|(ty, _)| ty == wanted) else {
				Diagnostic::spanned(
					binding.source.span().unwrap(),
					Level::Error,
					format!(
						"no {} on this widget or its ancestors",
						wanted.to_token_stream()
					),
				)
				.emit();
				continue;
			};
			let from = binding.property.unraw().to_string().replace('_', "-");
			let to = binding.target.unraw().to_string().replace('_', "-");
			let invert = binding.invert.then(|| quote! { .invert_boolean() });
			bindings.push(quote! {
				#source.bind_property(#from, &this, #to).sync_create() #invert .build();
			});
		}

		let mut named_children_setters = Vec::new();
		let mut named_children_builders = Vec::new();
		let mut children = Vec::new();
		for child in &self.children {
			match child {
				Child::Default(widget) => {
					children.push(widget.generate_builder(&scope, counter));
				}
				Child::WithSetter { setter, widget } => {
					named_children_setters.push(setter);
					named_children_builders.push(widget.generate_builder(&scope, counter));
				}
			}
		}

		let css_name = self.id.as_ref().map(|id| {
			let id = id.unraw().to_string();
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
			#(#declarations)*

			let this = #name::builder()
				#css_name
				#classes
				#(.#property_names(#property_values))*
				#(.#named_children_setters(&#named_children_builders))*
				.build();

			#(this.add_controller(#controllers.clone());)*
			#(#bindings)*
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
