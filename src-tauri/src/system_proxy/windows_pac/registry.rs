use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
    },
    core::{PCWSTR, w},
};

const INTERNET_SETTINGS: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");

pub(super) fn read_text(name: PCWSTR) -> Result<Option<String>, String> {
    let mut size = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            INTERNET_SETTINGS,
            name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status.ok().map_err(read_error)?;
    let mut value = vec![0_u16; (size as usize).div_ceil(size_of::<u16>())];
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            INTERNET_SETTINGS,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .map_err(read_error)?;
    let text = value.split(|&c| c == 0).next().unwrap_or_default();
    String::from_utf16(text)
        .map(Some)
        .map_err(|error| format!("读取已保存的 Windows 代理选项失败（{error}）"))
}

pub(super) fn write_text(name: PCWSTR, value: Option<&str>) -> Result<(), String> {
    let status = if let Some(value) = value {
        let text: Vec<_> = value.encode_utf16().chain([0]).collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                INTERNET_SETTINGS,
                name,
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                size_of_val(text.as_slice()) as u32,
            )
        }
    } else {
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, INTERNET_SETTINGS, name) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status
    };
    status
        .ok()
        .map_err(|error| format!("写入已保存的 Windows 代理选项失败（{error}）"))
}

fn read_error(error: windows::core::Error) -> String {
    format!("读取已保存的 Windows 代理选项失败（{error}）")
}
