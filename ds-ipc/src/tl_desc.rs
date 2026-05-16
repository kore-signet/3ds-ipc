mycelium_bitfield::bitfield! {
    #[derive(Eq, PartialEq)]
    pub struct Handles<u32> {
        const _PADDING = 1;
        pub const TRANSLATE_TYPE = 3;
        pub const CLOSE_FOR_CALLER: bool;
        pub const REPLACE_WITH_PROCESS_ID: bool;
        const _RESERVED = 20;
        pub const NUM_HANDLES = 6;
    }
}

impl Handles {
    pub fn move_handles(num_handles: u32) -> Handles {
        Handles::new()
            .with(Handles::TRANSLATE_TYPE, 0)
            .with(Handles::CLOSE_FOR_CALLER, true)
            .with(Handles::REPLACE_WITH_PROCESS_ID, false)
            .with(Handles::NUM_HANDLES, num_handles.saturating_sub(1))
    }

    pub fn share_handles(num_handles: u32) -> Handles {
        Handles::new()
            .with(Handles::TRANSLATE_TYPE, 0)
            .with(Handles::CLOSE_FOR_CALLER, false)
            .with(Handles::REPLACE_WITH_PROCESS_ID, false)
            .with(Handles::NUM_HANDLES, num_handles.saturating_sub(1))
    }

    pub fn current_process_handle() -> Handles {
        Handles::new()
            .with(Handles::TRANSLATE_TYPE, 0)
            .with(Handles::CLOSE_FOR_CALLER, false)
            .with(Handles::REPLACE_WITH_PROCESS_ID, true)
            .with(Handles::NUM_HANDLES, 0)
    }
}

mycelium_bitfield::bitfield! {
    #[derive(Eq, PartialEq)]
    pub struct StaticBuffer<u32> {
        const _PADDING = 1;
        pub const TRANSLATE_TYPE = 3;
        const _RESERVED = 6;
        pub const BUFFER_IDX = 4;
        pub const BUFFER_SIZE = 18;
    }
}

impl StaticBuffer {
    pub fn static_buffer(buffer_id: u8, buffer_size: u32) -> StaticBuffer {
        StaticBuffer::new()
            .with(StaticBuffer::TRANSLATE_TYPE, 1)
            .with(StaticBuffer::BUFFER_IDX, buffer_id as u32)
            .with(StaticBuffer::BUFFER_SIZE, buffer_size)
    }
}

mycelium_bitfield::bitfield! {
    #[derive(Eq, PartialEq)]
    pub struct MapBuffer<u32> {
        const _PADDING = 1;
        pub const PERMISSIONS = 2;
        pub const IS_MAP_BUFFERS: bool;
        pub const BUFFER_SIZE = 27;
    }
}

impl MapBuffer {
    pub fn map_buffer(buffer_size: u32, read: bool, write: bool) -> Self {
        MapBuffer::new()
            .with(
                MapBuffer::PERMISSIONS,
                if read & write {
                    3
                } else if write {
                    2
                } else {
                    1
                },
            )
            .with(MapBuffer::IS_MAP_BUFFERS, true)
            .with(MapBuffer::BUFFER_SIZE, buffer_size)
    }
}

pub fn ipc_desc_movehandle(handles: u32) -> u32 {
    Handles::move_handles(handles).bits()
}

pub fn ipc_desc_sharehandle(handles: u32) -> u32 {
    Handles::share_handles(handles).bits()
}

pub fn ipc_desc_curprocess() -> u32 {
    Handles::current_process_handle().bits()
}

pub fn ipc_desc_staticbuffer(len: usize, id: u8) -> u32 {
    StaticBuffer::static_buffer(id, len as u32).bits()
}

pub fn ipc_desc_mapbuffer(len: usize, read: bool, write: bool) -> u32 {
    MapBuffer::map_buffer(len as u32, read, write).bits()
}
