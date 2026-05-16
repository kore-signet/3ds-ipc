use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    DataStruct, DeriveInput, FieldsNamed, FieldsUnnamed, Ident, Token, parse_macro_input, punctuated::Punctuated,
};

#[proc_macro_derive(
    IPCSerializable,
    attributes(
        normal,
        map_buf,
        static_buf,
        move_handle,
        share_handle,
        cur_process,
        flatten,
        thread_static_buf
    )
)]
pub fn derive_ipc_ser(item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let DeriveInput {
        attrs: _,
        vis: _,
        ident,
        generics,
        data,
    } = parse_macro_input!(item as DeriveInput);
    let syn::Data::Struct(DataStruct {
        struct_token: _,
        fields,
        semi_token: _,
    }) = data
    else {
        panic!("ipcserializable is only derivable for structs ")
    };

    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let name = &ident;

    let mut field_names = vec![];
    let mut field_reads = vec![];
    let mut field_writes = vec![];

    for field in &fields {
        field_names.push(field.ident.clone().unwrap());
        field_reads.push(ParamKind::gen_read(field));
        field_writes.push(ParamKind::gen_write(field, None));
    }

    let ipc_ser = quote! {
        impl #impl_generics IPCSerializable for #name #ty_generics #where_clause {
            fn serialize(&self, out: &mut impl IPCWriter) {
                let Self { #(#field_names),* } = self;
                #(#field_writes)*
            }

            fn deserialize(normal: &mut impl IPCArgPuller, translate: &mut impl IPCArgPuller) -> Self {
                Self {
                    #(#field_names: #field_reads),*
                }
            }
        }
    };

    ipc_ser.into()
}

#[proc_macro_derive(
    IPCMessage,
    attributes(
        normal,
        map_buf,
        static_buf,
        move_handle,
        share_handle,
        cur_process,
        flatten,
        thread_static_buf
    )
)]
pub fn derive_ipc_message(item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let DeriveInput {
        attrs: _,
        vis: _,
        ident,
        generics,
        data,
    } = parse_macro_input!(item as DeriveInput);
    let syn::Data::Enum(syn::DataEnum { variants, .. }) = data else {
        panic!("ipc message only works with enums")
    };

    let mut deser_matches = vec![];
    let mut ser_matches = vec![];
    let mut cmd_codes = vec![];
    let standin_idents = [
        "a", "b", "c", "d", "e", "f", "g", "h", "j", "k", "l", "m", "n", "o", "p",
    ]
    .into_iter()
    .map(|v| Ident::new(v, proc_macro2::Span::call_site()))
    .collect::<Vec<Ident>>();

    for variant in variants {
        gen_variant_serdeser(
            &standin_idents,
            &variant,
            &mut cmd_codes,
            &mut ser_matches,
            &mut deser_matches,
        );
    }

    // let input = Enum::from_derive_input(&input).unwrap();
    // println!("{input:#?}");

    // let write_stmts = input.write_stmts();
    // let read_stmts = input.read_stmts();
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let name = ident;

    // let name = &input.ident;

    let ipc_msg = quote! {
        #[allow(unused_variables)]
        impl #impl_generics IPCMessage for #name #ty_generics #where_clause {
            fn command_code(&self) -> u32 {
                match self {
                    #(#cmd_codes)*
                }
            }

            fn serialize_msg(&self, out: &mut impl IPCWriter) {
                match self {
                    #(#ser_matches)*
                }
            }

            fn deserialize_msg(code: u32, normal: &mut impl IPCArgPuller, translate: &mut impl IPCArgPuller, thread_static_buf: &mut impl UnsafeIPCArgPuller) -> Self {
                match code {
                    #(#deser_matches)*
                    _ => todo!()
                }
            }
        }
    };

    ipc_msg.into()
    // todo!()
}

fn gen_variant_serdeser(
    standin_idents: &[Ident],
    variant: &syn::Variant,
    cmd_codes: &mut Vec<TokenStream>,
    ser_matches: &mut Vec<TokenStream>,
    deser_matches: &mut Vec<TokenStream>,
) {
    let syn::Variant {
        attrs: _,
        ident,
        fields,
        discriminant,
    } = variant;
    let disc = discriminant.clone().unwrap().1;

    match fields {
        syn::Fields::Named(FieldsNamed { named, .. }) => {
            let mut deser = vec![];
            let mut ser = vec![];
            let mut field_names = vec![];

            for field in named {
                field_names.push(field.ident.clone().unwrap());
                ser.push(ParamKind::gen_write(field, None));
                deser.push(ParamKind::gen_read(field));
            }

            deser_matches.push(quote! {
                #disc => {
                    Self::#ident {
                        #(#field_names: #deser),*
                    }
                },
            });

            ser_matches.push(quote! {
                Self::#ident { #(#field_names),* } => {
                    #(#ser)*
                },
            });

            cmd_codes.push(quote! {
                Self::#ident { .. } => #disc,
            });
        }
        syn::Fields::Unnamed(FieldsUnnamed { unnamed, .. }) => {
            let mut deser = vec![];
            let mut ser = vec![];
            let mut field_names = vec![];

            for (field, standin_ident) in unnamed.into_iter().zip(standin_idents) {
                field_names.push(standin_ident.clone());
                ser.push(ParamKind::gen_write(field, Some(standin_ident.clone())));
                deser.push(ParamKind::gen_read(field));
            }

            deser_matches.push(quote! {
                #disc => {
                    Self::#ident(
                        #(#deser),*
                    )
                },
            });

            ser_matches.push(quote! {
                Self::#ident ( #(#field_names),* ) => {
                    #(#ser)*
                },
            });

            cmd_codes.push(quote! {
                Self::#ident (..) => #disc,
            });
        }
        syn::Fields::Unit => {
            deser_matches.push(quote! {
                #disc => Self::#ident,
            });
            ser_matches.push(quote! {
                Self::#ident => {},
            });
            cmd_codes.push(quote! {
                Self::#ident => #disc,
            });
        }
    }
}

enum ParamKind {
    Normal,
    MoveHandle,
    ShareHandle,
    CurrentProcess,
    StaticBuffer(syn::Expr),
    ThreadStaticBuffer,
    MapBuffer { read: bool, write: bool },
    Flatten,
}

impl ParamKind {
    fn parse(attrs: &[syn::Attribute]) -> ParamKind {
        for attr in attrs {
            if attr.path().is_ident("normal") {
                return ParamKind::Normal;
            } else if attr.path().is_ident("move_handle") {
                return ParamKind::MoveHandle;
            } else if attr.path().is_ident("share_handle") {
                return ParamKind::ShareHandle;
            } else if attr.path().is_ident("cur_process") {
                return ParamKind::CurrentProcess;
            } else if attr.path().is_ident("static_buf") {
                let id = attr.parse_args::<syn::Expr>().unwrap();
                return ParamKind::StaticBuffer(id);
            } else if attr.path().is_ident("thread_static_buf") {
                return ParamKind::ThreadStaticBuffer
            } else if attr.path().is_ident("map_buf") {
                let flags: Punctuated<Ident, Token![,]> =
                    attr.parse_args_with(Punctuated::parse_terminated).unwrap();
                let (mut read, mut write) = (false, false);
                for flag in flags {
                    if flag == "read" {
                        read = true
                    };
                    if flag == "write" {
                        write = true
                    };
                }

                return ParamKind::MapBuffer { read, write };
            } else if attr.path().is_ident("flatten") {
                return ParamKind::Flatten;
            }
        }

        panic!("no attr determining parameter kind")
    }

    fn gen_write(field: &syn::Field, ident_override: Option<Ident>) -> TokenStream {
        let ident = field.ident.clone().or(ident_override).unwrap();
        let param_kind = ParamKind::parse(&field.attrs);
        match param_kind {
            ParamKind::Normal => {
                quote! { out.add_normal((#ident).as_ipc_args().as_ref()); }
            }
            ParamKind::MoveHandle => {
                quote! { out.add_translate(&[ds_ipc::tl_desc::ipc_desc_movehandle(1), *#ident ]); }
            }
            ParamKind::ShareHandle => {
                quote! { out.add_translate(&[ds_ipc::tl_desc::ipc_desc_sharehandle(1), *#ident ]); }
            }
            ParamKind::CurrentProcess => {
                quote! { out.add_translate(&[ds_ipc::tl_desc::ipc_desc_curprocess(), 0 ]); }
            }
            ParamKind::StaticBuffer(id) => {
                quote! { out.add_translate(&[ds_ipc::tl_desc::ipc_desc_staticbuffer(std::mem::size_of_val(*#ident), #id), #ident.as_ptr() as u32]); }
            }
            ParamKind::ThreadStaticBuffer => {
                quote! { out.add_thread_staticbuf(&[ds_ipc::tl_desc::ipc_desc_staticbuffer(std::mem::size_of_val(*#ident), 0), #ident.as_ptr() as u32]); }
            }
            ParamKind::MapBuffer { read, write } => {
                quote! { out.add_translate(&[ds_ipc::tl_desc::ipc_desc_mapbuffer(std::mem::size_of_val(*#ident), #read, #write), #ident.as_ptr() as u32]); }
            }
            ParamKind::Flatten => {
                quote! { #ident.serialize(out); }
            }
        }
    }

    fn gen_read(field: &syn::Field) -> TokenStream {
        let ty = &field.ty;
        let param_kind = ParamKind::parse(&field.attrs);
        match param_kind {
            ParamKind::Normal => quote! { <#ty>::from_ipc_args(normal) },
            ParamKind::MoveHandle => {
                quote! { { translate.pull(); translate.pull() } }
            }
            ParamKind::ShareHandle => {
                quote! {  { translate.pull(); translate.pull() } }
            }
            ParamKind::CurrentProcess => {
                quote! { { translate.pull(); translate.pull() } }
            }
            ParamKind::StaticBuffer(_id) => {
                quote! {
                    {
                        let desc = translate.pull();
                        <#ty>::from_ipc_staticbuf(desc, translate.pull())
                    }
                }
            }
            ParamKind::ThreadStaticBuffer => {
                quote! {
                    {
                        let desc = unsafe { thread_static_buf.pull_unchecked() };
                        <#ty>::from_ipc_staticbuf(desc, unsafe { thread_static_buf.pull_unchecked() })
                    }
                }
            }
            ParamKind::MapBuffer { read: _, write: _ } => {
                quote! {
                    {
                        let desc = translate.pull();
                        <#ty>::from_ipc_mappedbuf(desc, translate.pull())
                    }
                }
            }
            ParamKind::Flatten => {
                quote! {
                    {
                        <#ty>::deserialize(normal, translate)
                    }
                }
            }
        }
    }
}

// #[derive(Debug, Clone, darling::FromMeta)]
// enum ParamKind {
//     Normal,
//     MoveHandle,
//     ShareHandle,
//     CurrentProcess,
//     StaticBuffer { id: u8 },
//     MappedBuffer { read: Flag, write: Flag },
// }
