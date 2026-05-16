use ctru_sys::getThreadStaticBuffers;
use smallvec::SmallVec;

use crate::tl_desc::{self, MapBuffer, StaticBuffer};

mycelium_bitfield::bitfield! {
    #[derive(Eq, PartialEq)]
    pub struct IPCHeader<u32> {
        pub const TRANSLATE_PARAMS = 6;

        pub const NORMAL_PARAMS = 6;

        pub const _UNUSED = 4;

        pub const COMMAND_ID = 16;
    }
}

pub trait IPCMessage {
    fn command_code(&self) -> u32;
    fn serialize_msg(&self, out: &mut impl IPCWriter);
    fn deserialize_msg(
        code: u32,
        normal: &mut impl IPCArgPuller,
        translate: &mut impl IPCArgPuller,
        thread_static_buf: &mut impl UnsafeIPCArgPuller
    ) -> Self;
}

pub trait IPCWriter {
    fn add_normal(&mut self, data: &[u32]);
    fn add_translate(&mut self, data: &[u32]);
    fn add_thread_staticbuf(&mut self, data: &[u32]);
}

pub trait IPCArgPuller {
    fn pull(&mut self) -> u32;
}

pub trait UnsafeIPCArgPuller {
    unsafe fn pull_unchecked(&mut self) -> u32;
}

pub trait IPCReader {
    fn normal_args(&mut self) -> &mut impl IPCArgPuller;
    fn translate_args(&mut self) -> &mut impl IPCArgPuller;
}

pub trait IPCSerializable {
    fn serialize(&self, out: &mut impl IPCWriter);
    fn deserialize(
        normal_args: &mut impl IPCArgPuller,
        translate_args: &mut impl IPCArgPuller,
    ) -> Self;
}

pub trait AsIPCArgs {
    fn as_ipc_args(&self) -> impl AsRef<[u32]>;
}

pub trait FromIPCArgs {
    fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self;
}

pub trait FromIPCBuf {
    fn from_ipc_mappedbuf(desc: u32, arg: u32) -> Self;
    fn from_ipc_staticbuf(desc: u32, arg: u32) -> Self;
}

impl<T: Sized> FromIPCBuf for &[T] {
    fn from_ipc_mappedbuf(desc: u32, arg: u32) -> Self {
        let size = tl_desc::MapBuffer::from_bits(desc).get(MapBuffer::BUFFER_SIZE);
        let arg = arg as *const T;
        if arg.is_null() || !arg.is_aligned() {
            panic!("Invalid ptr in TL args!")
        }

        unsafe { std::slice::from_raw_parts(arg, size as usize / std::mem::size_of::<T>()) }
    }

    fn from_ipc_staticbuf(desc: u32, arg: u32) -> Self {
        let size = tl_desc::StaticBuffer::from_bits(desc).get(StaticBuffer::BUFFER_SIZE);
        let arg = arg as *const T;
        if arg.is_null() || !arg.is_aligned() {
            panic!("Invalid ptr in TL args!")
        }

        unsafe { std::slice::from_raw_parts(arg, size as usize / std::mem::size_of::<T>()) }
    }
}

impl<T: Sized> FromIPCBuf for &mut [T] {
    fn from_ipc_mappedbuf(desc: u32, arg: u32) -> Self {
        let size = tl_desc::MapBuffer::from_bits(desc).get(MapBuffer::BUFFER_SIZE);
        let arg = arg as *mut T;
        if arg.is_null() || !arg.is_aligned() {
            panic!("Invalid ptr in TL args!")
        }

        unsafe { std::slice::from_raw_parts_mut(arg, size as usize / std::mem::size_of::<T>()) }
    }

    fn from_ipc_staticbuf(desc: u32, arg: u32) -> Self {
        let size = tl_desc::StaticBuffer::from_bits(desc).get(StaticBuffer::BUFFER_SIZE);
        let arg = arg as *mut T;
        if arg.is_null() || !arg.is_aligned() {
            panic!("Invalid ptr in TL args!")
        }

        unsafe { std::slice::from_raw_parts_mut(arg, size as usize / std::mem::size_of::<T>()) }
    }
}

impl AsIPCArgs for i32 {
    fn as_ipc_args(&self) -> impl AsRef<[u32]> {
        [*self as u32]
    }
}

impl AsIPCArgs for u32 {
    fn as_ipc_args(&self) -> impl AsRef<[u32]> {
        [*self]
    }
}

impl AsIPCArgs for u64 {
    fn as_ipc_args(&self) -> impl AsRef<[u32]> {
        [*self as u32, (*self >> 32) as u32]
    }
}

impl FromIPCArgs for u32 {
    fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
        args.pull()
    }
}

impl FromIPCArgs for u64 {
    fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
        args.pull() as u64 | (args.pull() as u64) << 32
    }
}

impl FromIPCArgs for i32 {
    fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
        args.pull() as i32
    }
}

#[derive(Debug)]
pub struct IPCMessageBuilder {
    pub code: u32,
    pub normal_params: SmallVec<[u32; 8]>,
    pub tl_params: SmallVec<[u32; 4]>,
    pub thread_staticbuffers: SmallVec<[u32; 4]>
}

impl IPCWriter for IPCMessageBuilder {
    fn add_normal(&mut self, data: &[u32]) {
        self.normal_params.extend_from_slice(data);
    }

    fn add_translate(&mut self, data: &[u32]) {
        self.tl_params.extend_from_slice(data);
    }

    fn add_thread_staticbuf(&mut self, data: &[u32]) {
        self.thread_staticbuffers.extend_from_slice(data);
    }
}

impl IPCMessageBuilder {
    pub fn header(&self) -> IPCHeader {
        IPCHeader::new()
            .with(IPCHeader::COMMAND_ID, self.code)
            .with(IPCHeader::NORMAL_PARAMS, self.normal_params.len() as u32)
            .with(IPCHeader::TRANSLATE_PARAMS, self.tl_params.len() as u32)
    }

    pub fn serialize(message: &impl IPCMessage) -> IPCMessageBuilder {
        let mut builder = IPCMessageBuilder {
            code: message.command_code(),
            normal_params: SmallVec::new(),
            tl_params: SmallVec::new(),
            thread_staticbuffers: SmallVec::new()
        };
        message.serialize_msg(&mut builder);
        builder
    }
}

pub struct IPCArgPullerVec(SmallVec<[u32; 8]>);

impl From<Vec<u32>> for IPCArgPullerVec {
    fn from(mut value: Vec<u32>) -> Self {
        value.reverse();
        IPCArgPullerVec(value.into())
    }
}

impl From<SmallVec<[u32; 8]>> for IPCArgPullerVec {
    fn from(mut value: SmallVec<[u32; 8]>) -> Self {
        value.reverse();
        IPCArgPullerVec(value)
    }
}

impl IPCArgPuller for IPCArgPullerVec {
    fn pull(&mut self) -> u32 {
        self.0.pop().unwrap()
    }
}

pub struct IPCThreadStaticBufPuller { 
    ptr: *const u32
}

impl IPCThreadStaticBufPuller {
    pub fn new() -> Self {
        Self {
            ptr: unsafe { getThreadStaticBuffers() }
        }
    }
}

impl UnsafeIPCArgPuller for IPCThreadStaticBufPuller  {
    unsafe fn pull_unchecked(&mut self) -> u32 {
        let val = unsafe { self.ptr.read() };
        self.ptr = unsafe { self.ptr.add(1) };
        val
    }
}

#[macro_export]
macro_rules! impl_ipc_args_for_newty {
    ($v:ident, $t:ty) => {
        impl AsIPCArgs for $v {
            fn as_ipc_args(&self) -> impl AsRef<[u32]> {
                self.0.as_ipc_args()
            }
        }

        impl FromIPCArgs for $v {
            fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
                $v(<$t>::from_ipc_args(args))
            }
        }
    };
}

#[macro_export]
macro_rules! impl_ipc_args_for_bitflags {
    ($v:ident) => {
        impl AsIPCArgs for $v {
            fn as_ipc_args(&self) -> impl AsRef<[u32]> {
                [self.bits() as u32]
            }
        }

        impl FromIPCArgs for $v {
            fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
                <$v>::from_bits(args.pull() as _).unwrap()
            }
        }
    };
}

#[macro_export]
macro_rules! impl_ipc_args_for_enum {
    ($v:ident) => {
        impl AsIPCArgs for $v {
            fn as_ipc_args(&self) -> impl AsRef<[u32]> {
                [*self as u32]
            }
        }

        impl FromIPCArgs for $v {
            fn from_ipc_args(args: &mut impl IPCArgPuller) -> Self {
                <$v>::from_repr(args.pull()).unwrap()
            }
        }
    };
}
