use std::marker::PhantomData;

use ctru_sys::{getThreadCommandBuffer, getThreadStaticBuffers, svcAcceptSession, svcCloseHandle, svcCreatePort, svcCreateSessionToPort, svcReplyAndReceive, svcSendSyncRequest};
pub use ds_ipc_macros::{IPCMessage, IPCSerializable};
use smallvec::SmallVec;


pub mod tl_desc;

mod serde;
pub use serde::*;


pub type DSResult<T> = Result<T, ctru::Error>;

#[macro_export]
macro_rules! ds_try {
    ($v:expr) => {
        let result: ctru_sys::Result = $v;
        ctru::error::ResultCode(result)?;
    };
}



pub struct IPCBufGuard {
    ptr: *mut u32,
    threadlocal_storage: SmallVec<[u32; 4]> // needed for some requests, which clobber thread staticbuffers
}

impl IPCBufGuard {
    pub unsafe fn acquire() -> Self {
        IPCBufGuard { ptr: unsafe { getThreadCommandBuffer() }, threadlocal_storage: SmallVec::new() }
    }

    pub fn write(&mut self, msg: &impl IPCMessage) {
        let msg = IPCMessageBuilder::serialize(msg);
        unsafe { self.ptr.write(msg.header().bits()) };
        unsafe {
            std::ptr::copy_nonoverlapping(
                msg.normal_params.as_ptr(),
                self.ptr.add(1),
                msg.normal_params.len(),
            )
        };
        unsafe {
            std::ptr::copy_nonoverlapping(
                msg.tl_params.as_ptr(),
                self.ptr.add(1).add(msg.normal_params.len()),
                msg.tl_params.len(),
            )
        };

        if !msg.thread_staticbuffers.is_empty() {
            let thread_staticbufs = unsafe { getThreadStaticBuffers() };
            self.threadlocal_storage.resize(msg.thread_staticbuffers.len(), 0);
            unsafe {
                std::ptr::copy_nonoverlapping(thread_staticbufs, self.threadlocal_storage.as_mut_ptr(), msg.thread_staticbuffers.len());
            }

            unsafe {
                std::ptr::copy_nonoverlapping(msg.thread_staticbuffers.as_ptr(), thread_staticbufs, msg.thread_staticbuffers.len());
            }
        }
    }

    pub fn read<R: IPCMessage>(&mut self) -> R {
        let code = IPCHeader::from_bits(unsafe { self.ptr.read() });
        let mut normal_args = smallvec::smallvec![0u32; code.get(IPCHeader::NORMAL_PARAMS) as usize];
        let mut translate_args = smallvec::smallvec![0u32; code.get(IPCHeader::TRANSLATE_PARAMS) as usize];

        unsafe {
            std::ptr::copy_nonoverlapping(
                self.ptr.add(1),
                normal_args.as_mut_ptr(),
                normal_args.len(),
            )
        };
        unsafe {
            std::ptr::copy_nonoverlapping(
                self.ptr.add(1).add(normal_args.len()),
                translate_args.as_mut_ptr(),
                translate_args.len(),
            )
        };

        let mut normal_args: IPCArgPullerVec = normal_args.into();
        let mut translate_args: IPCArgPullerVec = translate_args.into();

        R::deserialize_msg(
            code.get(IPCHeader::COMMAND_ID),
            &mut normal_args,
            &mut translate_args,
            &mut IPCThreadStaticBufPuller::new()
        )
    }

    pub fn unclobber_threadlocal_storage(&mut self) {
        if self.threadlocal_storage.is_empty() {
            return;
        }

        let thread_storage = unsafe { getThreadStaticBuffers() };
        unsafe {
            std::ptr::copy_nonoverlapping(self.threadlocal_storage.as_ptr(), thread_storage, self.threadlocal_storage.len());
        }

        self.threadlocal_storage.truncate(0);

    }

    pub fn send_request<T: IPCMessage, R: IPCMessage>(&mut self, handle: u32, req: &T) -> DSResult<R> {
        self.write(req);
        let res = unsafe { svcSendSyncRequest(handle) };
        self.unclobber_threadlocal_storage();
        ds_try!(res);
        Ok(self.read())
    }

    pub unsafe fn reply_and_receive(&mut self, idx: &mut i32, listen: &[u32], reply_target: u32) -> i32 {
        unsafe { svcReplyAndReceive(idx, listen.as_ptr(), listen.len() as i32, reply_target) }
    }
}


pub struct IPCClientPort<T: IPCMessage, R: IPCMessage> {
    port: u32,
    _spooky: PhantomData<(T, R)>
}

impl<T: IPCMessage, R: IPCMessage> IPCClientPort<T, R> {
    pub unsafe fn from_raw(handle: u32) -> IPCClientPort<T, R> {
        IPCClientPort { port: handle, _spooky: PhantomData }
    }
    
    pub fn make_session(&self) -> DSResult<IPCClientSession<T, R>> {
        let mut session = 0;
        ds_try!(unsafe { svcCreateSessionToPort(&mut session, self.port) });
        Ok(unsafe {IPCClientSession::from_raw(session)})
    }

    // unclear if this is safe or not?
    pub unsafe fn duplicate(&self) -> IPCClientPort<T, R> {
        Self { port: self.port, _spooky: PhantomData }
    }
}

pub struct IPCClientSession<T: IPCMessage, R: IPCMessage> {
    pub session: u32,
    _spooky: PhantomData<(T, R)>
}

impl<T: IPCMessage, R: IPCMessage> IPCClientSession<T, R> {
    pub fn request(&self, message: &T) -> DSResult<R> {
        unsafe { IPCBufGuard::acquire() }.send_request(self.session, message)
    }

    pub unsafe fn from_raw(session: u32) -> IPCClientSession<T, R> {
        IPCClientSession { session, _spooky: PhantomData }
    }
}

impl<T: IPCMessage, R: IPCMessage> Drop for IPCClientSession<T, R> {
    fn drop(&mut self) {
        unsafe { svcCloseHandle(self.session) };
    }
}

pub struct IPCServer<T: IPCMessage, R: IPCMessage> {
    pub server_port: u32,
    pub client_port: u32,
    pub clients: Vec<u32>,
    pub additional_handles: Vec<u32>,
    _spooky: PhantomData<(T, R)>,
}

pub trait IPCServerHandler<T: IPCMessage, R: IPCMessage> {
    fn handle_request(&mut self, request: T, server: &mut IPCServer<T, R>) -> R;
    fn handle_additional_oshandle(&mut self, handle: u32, server: &mut IPCServer<T, R>);
}

impl<T: IPCMessage, R: IPCMessage> IPCServer<T, R> {
    pub fn new() -> DSResult<(Self, IPCClientPort<T, R>)> {
        let mut server_port = 0;
        let mut client_port = 0;
        
        ds_try!(unsafe {
            svcCreatePort(&mut server_port, &mut client_port, core::ptr::null(), 32)
        });
        Ok((IPCServer {
            server_port,
            client_port,
            clients: Vec::new(),
            additional_handles: Vec::new(),
            _spooky: PhantomData,
        }, unsafe { IPCClientPort::from_raw(client_port) }))
    }

    pub fn client(&self) -> IPCClientPort<T, R> {
        unsafe { IPCClientPort::from_raw(self.client_port) }
    }

    pub fn add_handle_to_list(&mut self, handle: u32) {
        self.additional_handles.push(handle);
    }

    pub fn run(mut self, mut handler: impl IPCServerHandler<T, R>) {
        let mut reply_target = 0;

        let mut listen = vec![self.server_port];

        let mut ipc = unsafe { IPCBufGuard::acquire() };

        loop {
            listen.clear();
            listen.push(self.server_port);
            listen.extend_from_slice(&self.clients);
            listen.extend_from_slice(&self.additional_handles);

            let mut req_idx = 0;


            let res = unsafe {
                ipc.reply_and_receive(
                    &mut req_idx,
                    &listen[..],
                    reply_target,
                )
            };

            if res == 0xC920181Au32 as i32 {
                // disconnect
                reply_target = 0;
                self.clients.remove((req_idx - 1) as usize);
                continue;
            }

            if req_idx == 0 {
                let mut new_handle = 0;
                // TODO: handle res
                let _res = unsafe { svcAcceptSession(&mut new_handle, listen[0]) };
                if new_handle != 0 {
                    self.clients.push(new_handle);
                }

                reply_target = 0;
                continue;
            } else if req_idx > 0 && req_idx < (1 + self.clients.len() as i32) {
                reply_target = listen[req_idx as usize];
                let handler_res = handler.handle_request(ipc.read::<T>(), &mut self);
                ipc.write(&handler_res);
            } else {
                // panic!();
                reply_target = 0;

                let handle = self
                    .additional_handles
                    .remove((req_idx - (1 + self.clients.len() as i32)) as usize);
                handler.handle_additional_oshandle(handle, &mut self);
            }
        }
    }
}
