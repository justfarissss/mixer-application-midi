//! Native file / folder pickers (IFileOpenDialog).

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, FILEOPENDIALOGOPTIONS, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

pub(crate) struct ComApt(bool);

impl ComApt {
    pub(crate) fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let already = hr.0 == 0x80010106u32 as i32; // RPC_E_CHANGED_MODE: COM already initialised
        Self(!already)
    }
}

impl Drop for ComApt {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Show an open-file dialog titled `title`. Returns the selected path.
pub fn pick_file(title: &str) -> Option<String> {
    show_dialog(
        title,
        FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST,
    )
}

/// Show a folder picker dialog titled `title`. Returns the selected folder.
pub fn pick_folder(title: &str) -> Option<String> {
    show_dialog(title, FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_PICKFOLDERS)
}

fn show_dialog(title: &str, flags: FILEOPENDIALOGOPTIONS) -> Option<String> {
    let _apt = ComApt::new();
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let options = dialog.GetOptions().ok()?;
        let _ = dialog.SetOptions(options | flags);
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = dialog.SetTitle(PCWSTR(wide.as_ptr()));
        dialog.Show(None).ok()?;
        let item: IShellItem = dialog.GetResult().ok()?;
        let name: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
        s
    }
}
