#![feature(proc_macro_diagnostic)]

use std::{collections::HashMap, fs::read_to_string, str::FromStr};

use gml_parser::{BindingSource, File, Object};
use proc_macro::{Diagnostic, Level, TokenStream};
use proc_macro2::{Group, TokenStream as TokenStream2, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::{
	Ident, LitStr, PatType, Path, Token, Visibility, braced,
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
	let file = parse_macro_input!(input_ui as File);

	let mut builder = Builder::default();
	builder.build(&base_file_path, input, &file).into()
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

#[derive(Default)]
struct Builder<'a> {
	counter: usize,
	ids: HashMap<&'a Ident, &'a Path>,
	builders: Vec<(Ident, TokenStream2)>,
	post_init: Vec<TokenStream2>,
	// add_controller take the controller by value, so do it at the end
	post_post_init: Vec<TokenStream2>,
	type_scope: Vec<(&'a Path, Ident)>,
}

impl<'a> Builder<'a> {
	fn build(&mut self, path: &str, input: Input, file: &'a File) -> TokenStream2 {
		self.object(&file.tree, &format_ident!("__gml_parent_of_root_widget"));

		let mod_name = format_ident!("__gml_private_{}", input.name.to_string().to_lowercase());
		let imports = &file.imports;
		let vis = input.vis;
		let name = input.name;
		let args = input.args;

		let ids = self.ids.keys();
		let types = self.ids.values();
		let builders_names = self.builders.iter().map(|(name, _)| name);
		let builders_values = self.builders.iter().map(|(_, value)| value);
		let post_init = &self.post_init;
		let post_post_init = &self.post_post_init;
		let ids2 = self.ids.keys();
		quote! {
			#[doc(hidden)]
			mod #mod_name {
				use super::*;
				use ::gtk4::prelude::*;
				#(#imports)*

				// force recompilation when the file changes
				const _: &[u8] = include_bytes!(#path);

				pub struct #name {
					#(pub #ids: #types),*
				}

				impl #name {
					pub fn new(#args) -> Self {
						#(let #builders_names = #builders_values;)*
						#(#post_init)*
						#(#post_post_init)*

						Self {
							#(#ids2),*
						}
					}
				}
			}

			#vis use #mod_name::#name;
		}
	}

	fn object(&mut self, object: &'a Object, parent: &Ident) -> Ident {
		let variable_name = if let Some(id) = &object.id {
			if let Some(old_id) = self.ids.get(id) {
				Diagnostic::spanned(
					id.span().unwrap(),
					Level::Error,
					format!("duplicated id: {id}"),
				)
				.span_note(old_id.span().unwrap(), "id already used here")
				.emit();
			}
			self.ids.insert(id, &object.path);
			id.clone()
		} else {
			self.counter += 1;
			format_ident!("__gml_object_{}", self.counter)
		};

		let name = &object.path;
		let css_name = object.id.as_ref().map(|id| {
			let id = id.unraw().to_string();
			quote! { .name(#id) }
		});
		let classes = if object.classes.is_empty() {
			None
		} else {
			let classes = object.classes.iter().map(|class| class.unraw().to_string());
			Some(quote! { .css_classes([#(#classes),*]) })
		};
		let property_names = object.properties.keys();
		let property_values = object.properties.values();
		let builder = quote! {
			#name::builder()
				#css_name
				#classes
				#(.#property_names(#property_values))*
				.build()
		};
		self.builders.push((variable_name.clone(), builder));

		for (_, controller) in &object.controllers {
			let controller_name = self.object(controller, &variable_name);
			if self.ids.contains_key(&controller_name) {
				// add_controller moves the controller, we need to keep a copy
				self.post_post_init
					.push(quote! { #variable_name.add_controller(#controller_name.clone()); });
			} else {
				self.post_post_init
					.push(quote! { #variable_name.add_controller(#controller_name); });
			}
			self.type_scope.push((&controller.path, controller_name));
		}

		for binding in &object.bindings {
			let target_property = binding
				.target_property
				.unraw()
				.to_string()
				.replace('_', "-");
			let invert = binding.invert.then(|| quote! { .invert_boolean() });

			let source_object = match &binding.source_object {
				BindingSource::ById(ident) => ident,
				BindingSource::ByType(path) => {
					// at this point controllers on the current widget are in scope,
					// but not the widget itself nor its children
					let Some((_, source)) =
						self.type_scope.iter().rev().find(|(ty, _)| *ty == path)
					else {
						Diagnostic::spanned(
							path.span().unwrap(),
							Level::Error,
							format!(
								"no {} on this widget or its ancestors",
								path.to_token_stream()
							),
						)
						.emit();
						continue;
					};
					source
				}
				BindingSource::Parent => parent,
			};
			let source_property = binding
				.source_property
				.unraw()
				.to_string()
				.replace('_', "-");
			self.post_init.push(quote! {
				#source_object
					.bind_property(#source_property, &#variable_name, #target_property)
					.sync_create()
					#invert
					.build();
			});
		}

		for signal_handler in &object.signal_handlers {
			let method = format_ident!("connect_{}", signal_handler.signal.unraw());
			let args = &signal_handler.args;
			let body = replace_self(signal_handler.body.to_token_stream());
			self.post_init.push(quote! {
				#variable_name.#method(move |__self, #args| { #body; });
			});
		}

		// make ourself in scope for children
		self.type_scope.push((&object.path, variable_name.clone()));

		for ((_, setter), child) in &object.children_with_setter {
			let child = self.object(child, &variable_name);
			let setter = format_ident!("set_{}", setter);
			self.post_init
				.push(quote! { #variable_name.#setter(Some(&#child)); });
		}

		for child in &object.children {
			let child = self.object(child, &variable_name);
			self.post_init
				.push(quote! { #variable_name.append(&#child); });
		}

		self.type_scope.pop(); // current object
		for _ in &object.controllers {
			self.type_scope.pop();
		}

		variable_name
	}
}

fn replace_self(tokens: TokenStream2) -> TokenStream2 {
	tokens
		.into_iter()
		.map(|token| match token {
			TokenTree::Ident(ident) if ident == "self" => {
				TokenTree::Ident(Ident::new("__self", ident.span()))
			}
			TokenTree::Group(group) => {
				let mut new = Group::new(group.delimiter(), replace_self(group.stream()));
				new.set_span(group.span());
				TokenTree::Group(new)
			}
			other => other,
		})
		.collect()
}
