//! The VST3 side of ARA: the three interfaces an ARA plugin's classes answer, defined by hand in
//! the style of the generated bindings (they are not part of the VST3 headers the bindings come
//! from), over opaque pointers so this crate needs nothing of the ARA types.
//!
//! - `ARA::IMainFactory` (the factory's ARA class): `getFactory`.
//! - `ARA::IPlugInEntryPoint` (the component): `getFactory` and the deprecated
//!   `bindToDocumentController`, which means "all three roles".
//! - `ARA::IPlugInEntryPoint2` (the component): `bindToDocumentControllerWithRoles`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use vst3::Steinberg::{FUnknown, FUnknownVtbl, TUID, kResultOk};
use vst3::com_scrape_types::{
    Class, Construct, Guid, Header, Inherits, Interface, Unknown, Wrapper,
};
use vst3::uid;

/// A class id as the 16 bytes a query compares.
const fn guid(t: TUID) -> Guid {
    let mut g = [0u8; 16];
    let mut i = 0;
    while i < 16 {
        g[i] = t[i] as u8;
        i += 1;
    }
    g
}

/// Defines one hand-written COM interface: the struct, its table, its trait and the glue that
/// lets a [`Class`] implement it, exactly as the generated bindings do for the VST3 interfaces.
macro_rules! com_interface {
    (
        $name:ident, $vtbl:ident, $trait_:ident, $iid:expr,
        { $( fn $m:ident ( $( $a:ident : $t:ty ),* $(,)? ) -> $r:ty ; )* }
    ) => {
        /// The interface: a pointer to its table.
        #[repr(C)]
        #[derive(Copy, Clone)]
        pub struct $name {
            /// The table.
            pub vtbl: *const $vtbl,
        }

        // SAFETY: the interface is a pointer to a static table of functions.
        unsafe impl Send for $name {}
        // SAFETY: as above.
        unsafe impl Sync for $name {}
        // SAFETY: the table starts with the `FUnknown` table.
        unsafe impl Inherits<FUnknown> for $name {}

        impl Unknown for $name {
            #[inline]
            unsafe fn query_interface(this: *mut Self, iid: &Guid) -> Option<*mut c_void> {
                let ptr = this.cast::<FUnknown>();
                let mut obj = std::ptr::null_mut();
                // SAFETY: the object's own table; the id is 16 bytes.
                let result = unsafe { ((*(*ptr).vtbl).queryInterface)(ptr, iid.as_ptr().cast::<TUID>(), &mut obj) };
                if result == kResultOk { Some(obj) } else { None }
            }
            #[inline]
            unsafe fn add_ref(this: *mut Self) -> usize {
                let ptr = this.cast::<FUnknown>();
                // SAFETY: the object's own table.
                unsafe { ((*(*ptr).vtbl).addRef)(ptr) as usize }
            }
            #[inline]
            unsafe fn release(this: *mut Self) -> usize {
                let ptr = this.cast::<FUnknown>();
                // SAFETY: the object's own table.
                unsafe { ((*(*ptr).vtbl).release)(ptr) as usize }
            }
        }

        // SAFETY: the type is a single table pointer, and its table starts with `FUnknown`'s.
        unsafe impl Interface for $name {
            type Vtbl = $vtbl;
            const IID: Guid = guid($iid);
            #[inline]
            fn inherits(iid: &Guid) -> bool {
                iid == &Self::IID || FUnknown::inherits(iid)
            }
        }

        /// The table.
        #[repr(C)]
        #[derive(Copy, Clone)]
        pub struct $vtbl {
            /// `FUnknown`.
            pub base: FUnknownVtbl,
            $(
                /// A method.
                // SAFETY: the pointer type only; calling one is the caller's `unsafe` block.
                pub $m: unsafe extern "system" fn(this: *mut $name $( , $a: $t )*) -> $r,
            )*
        }

        /// What a class implements to answer the interface.
        pub trait $trait_ {
            $(
                /// A method.
                #[allow(non_snake_case)]
                unsafe fn $m(&self $( , $a: $t )*) -> $r;
            )*
        }

        impl $name {
            const fn make_vtbl<C, W, const OFFSET: isize>() -> $vtbl
            where
                C: $trait_ + Class,
                W: Wrapper<C>,
            {
                $(
                    // SAFETY: a COM method called by the host on an object this crate made.
                    unsafe extern "system" fn $m<C, W, const OFFSET: isize>(this: *mut $name $( , $a: $t )*) -> $r
                    where
                        C: $trait_ + Class,
                        W: Wrapper<C>,
                    {
                        // SAFETY: `this` is the interface pointer of an object of class `C`
                        // laid out by `ComWrapper`, `OFFSET` bytes into its header.
                        unsafe {
                            let header_ptr = this.cast::<u8>().offset(-OFFSET).cast::<Header<C>>();
                            let ptr = <W as Wrapper<C>>::data_from_header(header_ptr);
                            (*ptr).$m($( $a ),*)
                        }
                    }
                )*
                $vtbl {
                    base: FUnknown::make_vtbl::<C, W, OFFSET>(),
                    $( $m: $m::<C, W, OFFSET>, )*
                }
            }
        }

        // SAFETY: the table `make_vtbl` builds is a valid table of this interface.
        unsafe impl<C, W, const OFFSET: isize> Construct<C, W, OFFSET> for $name
        where
            C: $trait_ + Class,
            W: Wrapper<C>,
        {
            const OBJ: Self = $name { vtbl: &Self::make_vtbl::<C, W, OFFSET>() };
        }
    };
}

com_interface!(
    IMainFactory,
    IMainFactoryVtbl,
    IMainFactoryTrait,
    uid(0xDB2A_1669, 0xFAFD_42A5, 0xA82F_864F, 0x7B68_72EA),
    {
        fn getFactory() -> *const c_void;
    }
);

com_interface!(
    IPlugInEntryPoint,
    IPlugInEntryPointVtbl,
    IPlugInEntryPointTrait,
    uid(0x1281_4E54, 0xA1CE_4076, 0x82B9_6813, 0x1695_0BD6),
    {
        fn getFactory() -> *const c_void;
        fn bindToDocumentController(controller: *mut c_void) -> *const c_void;
    }
);

com_interface!(
    IPlugInEntryPoint2,
    IPlugInEntryPoint2Vtbl,
    IPlugInEntryPoint2Trait,
    uid(0xCD9A_5913, 0xC9EB_46D7, 0x96CA_53AD, 0xD1DB_89F5),
    {
        fn bindToDocumentControllerWithRoles(
            controller: *mut c_void,
            known: i32,
            assigned: i32,
        ) -> *const c_void;
    }
);
