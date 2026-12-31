// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! Windows 原生文件拖放支持。
//!
//! Slint 1.19 的 winit 后端不处理 winit 的外部文件拖放事件（WindowEvent::DroppedFile 等），
//! 导致界面里的 DropArea 收不到从资源管理器拖入的文件。这里在窗口句柄上撤销 winit 注册的
//! OLE 目标并注册自己的 IDropTarget（CF_HDROP），把拖入/悬停/放下回调给界面层。

use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{E_NOINTERFACE, HWND, POINTL, S_OK};
use windows_sys::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
use windows_sys::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_NONE, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};

type Hresult = i32;
#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_IUNKNOWN: Guid = Guid {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_IDROPTARGET: Guid = Guid {
    data1: 0x0122,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[repr(C)]
struct IDropTargetVtbl {
    query_interface:
        unsafe extern "system" fn(*mut DropTarget, *const Guid, *mut *mut c_void) -> Hresult,
    add_ref: unsafe extern "system" fn(*mut DropTarget) -> u32,
    release: unsafe extern "system" fn(*mut DropTarget) -> u32,
    drag_enter:
        unsafe extern "system" fn(*mut DropTarget, *mut c_void, u32, POINTL, *mut u32) -> Hresult,
    drag_over: unsafe extern "system" fn(*mut DropTarget, u32, POINTL, *mut u32) -> Hresult,
    drag_leave: unsafe extern "system" fn(*mut DropTarget) -> Hresult,
    drop: unsafe extern "system" fn(*mut DropTarget, *mut c_void, u32, POINTL, *mut u32) -> Hresult,
}

static VTABLE: IDropTargetVtbl = IDropTargetVtbl {
    query_interface,
    add_ref,
    release,
    drag_enter,
    drag_over,
    drag_leave,
    drop: drop_callback,
};

#[repr(C)]
struct DropTarget {
    // COM 接口首字段必须是 vtable 指针
    vtbl: *const IDropTargetVtbl,
    ref_count: Cell<u32>,
    has_files: Cell<bool>,
    can_accept: Box<dyn Fn() -> bool>,
    on_hover: Box<dyn Fn(bool)>,
    on_drop: Box<dyn Fn(Vec<PathBuf>)>,
}

fn guid_eq(a: *const Guid, b: &Guid) -> bool {
    if a.is_null() {
        return false;
    }
    // SAFETY: COM 传入的 riid 在调用期间有效。
    let a = unsafe { &*a };
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

unsafe extern "system" fn query_interface(
    this: *mut DropTarget,
    riid: *const Guid,
    out: *mut *mut c_void,
) -> Hresult {
    if out.is_null() {
        return E_NOINTERFACE;
    }
    if guid_eq(riid, &IID_IUNKNOWN) || guid_eq(riid, &IID_IDROPTARGET) {
        // SAFETY: out 已判空，this 是注册时传入的有效接口指针。
        unsafe {
            *out = this as *mut c_void;
            add_ref(this);
        }
        S_OK
    } else {
        // SAFETY: out 已判空。
        unsafe { *out = std::ptr::null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn add_ref(this: *mut DropTarget) -> u32 {
    // SAFETY: this 由 OLE 在注册期间传入，指向静态存活的 DropTarget。
    let target = unsafe { &*this };
    let count = target.ref_count.get().saturating_add(1);
    target.ref_count.set(count);
    count
}

unsafe extern "system" fn release(this: *mut DropTarget) -> u32 {
    // 对象故意泄漏到进程退出，避免 winit 在窗口销毁时再次 RevokeDragDrop 带来的生命周期问题。
    let target = unsafe { &*this };
    let count = target.ref_count.get().saturating_sub(1).max(1);
    target.ref_count.set(count);
    count
}

// IDataObject 的 vtable 前缀：IUnknown 3 个方法之后即 GetData。
#[repr(C)]
struct IDataObjectPrefix {
    query_interface: *const c_void,
    add_ref: *const c_void,
    release: *const c_void,
    get_data: unsafe extern "system" fn(*mut c_void, *const FORMATETC, *mut STGMEDIUM) -> Hresult,
}

// SAFETY: data 是 OLE 在拖放回调中传入的 IDataObject 指针，仅读取 CF_HDROP。
unsafe fn query_hdrop(data: *mut c_void) -> Option<STGMEDIUM> {
    if data.is_null() {
        return None;
    }
    let vtbl = unsafe { *(data as *const *const IDataObjectPrefix) };
    if vtbl.is_null() {
        return None;
    }
    let format = FORMATETC {
        cfFormat: CF_HDROP,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    };
    // SAFETY: STGMEDIUM 是纯 C 数据结构，全零初始化后由 GetData 填充。
    let mut medium: STGMEDIUM = unsafe { std::mem::zeroed() };
    // SAFETY: get_data 来自有效的 IDataObject vtable。
    let hr = unsafe { ((*vtbl).get_data)(data, &format, &mut medium) };
    if hr == S_OK { Some(medium) } else { None }
}

unsafe fn supports_files(data: *mut c_void) -> bool {
    match unsafe { query_hdrop(data) } {
        Some(mut medium) => {
            // SAFETY: medium 由成功的 GetData 返回，需要 ReleaseStgMedium 释放。
            unsafe { ReleaseStgMedium(&mut medium) };
            true
        }
        None => false,
    }
}

unsafe fn extract_paths(data: *mut c_void) -> Vec<PathBuf> {
    let Some(mut medium) = (unsafe { query_hdrop(data) }) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    // SAFETY: CF_HDROP 的 TYMED_HGLOBAL 媒介中 hGlobal 即 HDROP。
    let hdrop = unsafe { medium.u.hGlobal } as HDROP;
    // SAFETY: hdrop 在 ReleaseStgMedium 之前有效。
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
    for index in 0..count {
        // SAFETY: 先取长度再按长度分配缓冲区。
        let len = unsafe { DragQueryFileW(hdrop, index, std::ptr::null_mut(), 0) };
        if len == 0 {
            continue;
        }
        let mut buffer = vec![0u16; len as usize + 1];
        // SAFETY: buffer 长度足够容纳路径 + NUL。
        let copied =
            unsafe { DragQueryFileW(hdrop, index, buffer.as_mut_ptr(), buffer.len() as u32) };
        if copied > 0 {
            buffer.truncate(copied as usize);
            paths.push(PathBuf::from(String::from_utf16_lossy(&buffer)));
        }
    }
    // SAFETY: medium 由成功的 GetData 返回。
    unsafe { ReleaseStgMedium(&mut medium) };
    paths
}

unsafe extern "system" fn drag_enter(
    this: *mut DropTarget,
    data: *mut c_void,
    _key_state: u32,
    _point: POINTL,
    effect: *mut u32,
) -> Hresult {
    // SAFETY: this 在注册期间有效。
    let target = unsafe { &*this };
    let accept = (target.can_accept)() && unsafe { supports_files(data) };
    target.has_files.set(accept);
    // SAFETY: effect 由 OLE 传入。
    unsafe {
        *effect = if accept {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    };
    if accept {
        (target.on_hover)(true);
    }
    S_OK
}

unsafe extern "system" fn drag_over(
    this: *mut DropTarget,
    _key_state: u32,
    _point: POINTL,
    effect: *mut u32,
) -> Hresult {
    // SAFETY: this 在注册期间有效。
    let target = unsafe { &*this };
    // SAFETY: effect 由 OLE 传入。
    unsafe {
        *effect = if target.has_files.get() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    };
    S_OK
}

unsafe extern "system" fn drag_leave(this: *mut DropTarget) -> Hresult {
    // SAFETY: this 在注册期间有效。
    let target = unsafe { &*this };
    target.has_files.set(false);
    (target.on_hover)(false);
    S_OK
}

unsafe extern "system" fn drop_callback(
    this: *mut DropTarget,
    data: *mut c_void,
    _key_state: u32,
    _point: POINTL,
    effect: *mut u32,
) -> Hresult {
    // SAFETY: this 在注册期间有效。
    let target = unsafe { &*this };
    let accepted = (target.can_accept)() && target.has_files.get();
    let paths = if accepted {
        unsafe { extract_paths(data) }
    } else {
        Vec::new()
    };
    target.has_files.set(false);
    (target.on_hover)(false);
    if paths.is_empty() {
        // SAFETY: effect 由 OLE 传入。
        unsafe { *effect = DROPEFFECT_NONE };
    } else {
        // SAFETY: effect 由 OLE 传入。
        unsafe { *effect = DROPEFFECT_COPY };
        (target.on_drop)(paths);
    }
    S_OK
}

/// 在窗口上安装文件拖放目标（须在拥有窗口的 UI 线程调用）。返回是否注册成功。
pub fn install(
    hwnd: isize,
    can_accept: Box<dyn Fn() -> bool>,
    on_hover: Box<dyn Fn(bool)>,
    on_drop: Box<dyn Fn(Vec<PathBuf>)>,
) -> bool {
    if hwnd == 0 {
        return false;
    }
    let target = Box::into_raw(Box::new(DropTarget {
        vtbl: &VTABLE,
        ref_count: Cell::new(1),
        has_files: Cell::new(false),
        can_accept,
        on_hover,
        on_drop,
    }));
    let hwnd = hwnd as HWND;
    // SAFETY: hwnd 是当前进程的窗口句柄；此前 winit 已在该线程 OleInitialize 并注册了
    // 自己的 DropTarget，这里先撤销它再注册本模块的 CF_HDROP 目标。
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        let hr = RegisterDragDrop(hwnd, target as *mut c_void);
        if hr != S_OK {
            drop(Box::from_raw(target));
            return false;
        }
    }
    true
}
