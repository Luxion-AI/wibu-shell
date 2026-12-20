use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

const PAM_SUCCESS: c_int = 0;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
const PAM_CONV_ERR: c_int = 19;

#[repr(C)]
struct PamHandle {
    _private: [u8; 0],
}

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type PamConvFn = unsafe extern "C" fn(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata_ptr: *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Option<PamConvFn>,
    appdata_ptr: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service_name: *const c_char,
        user: *const c_char,
        pam_conversation: *const PamConv,
        pamh: *mut *mut PamHandle,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut PamHandle, pam_status: c_int) -> c_int;
    fn pam_strerror(pamh: *mut PamHandle, errnum: c_int) -> *const c_char;
}

struct ConvState {
    password: CString,
    last_error: Option<String>,
}

unsafe extern "C" fn pam_conv_callback(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata_ptr: *mut c_void,
) -> c_int {
    if num_msg <= 0 || msg.is_null() || resp.is_null() || appdata_ptr.is_null() {
        return PAM_CONV_ERR;
    }

    let state = unsafe { &mut *(appdata_ptr as *mut ConvState) };
    let count = num_msg as usize;
    let replies = unsafe { libc::calloc(count, std::mem::size_of::<PamResponse>()) } as *mut PamResponse;
    if replies.is_null() {
        return PAM_CONV_ERR;
    }

    for i in 0..count {
        let m_ptr = unsafe { *msg.add(i) };
        if m_ptr.is_null() {
            continue;
        }
        let m = unsafe { &*m_ptr };
        let reply = unsafe { &mut *replies.add(i) };
        match m.msg_style {
            PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON => {
                let dup = unsafe { libc::strdup(state.password.as_ptr()) };
                if dup.is_null() {
                    // Clean up already-allocated strings before returning error.
                    for j in 0..i {
                        let prev = unsafe { &mut *replies.add(j) };
                        if !prev.resp.is_null() {
                            unsafe { libc::free(prev.resp.cast::<c_void>()) };
                        }
                    }
                    unsafe { libc::free(replies.cast::<c_void>()) };
                    return PAM_CONV_ERR;
                }
                reply.resp = dup;
                reply.resp_retcode = 0;
            }
            PAM_ERROR_MSG => {
                if !m.msg.is_null() {
                    let text = unsafe { CStr::from_ptr(m.msg) }.to_string_lossy().trim().to_string();
                    if !text.is_empty() {
                        state.last_error = Some(text);
                    }
                }
            }
            PAM_TEXT_INFO => {}
            _ => {}
        }
    }

    unsafe {
        *resp = replies;
    }
    PAM_SUCCESS
}

/// Authenticate `username` with `password` via PAM (`login`, falling back to `system-auth`).
pub fn authenticate(username: &str, mut password: String) -> Result<(), String> {
    if username.trim().is_empty() {
        zeroize_string(&mut password);
        return Err("Missing username".into());
    }
    if password.is_empty() {
        return Err("Enter your password".into());
    }

    let c_user = CString::new(username).map_err(|_| "Invalid username".to_string())?;
    let c_pass = CString::new(password.as_bytes()).map_err(|_| {
        zeroize_string(&mut password);
        "Invalid password characters".to_string()
    })?;
    zeroize_string(&mut password);

    try_service("login", &c_user, c_pass.clone()).or_else(|first_err| {
        // Only fall back if PAM could not even start the "login" service.
        if first_err.starts_with("PAM start failed") {
            try_service("system-auth", &c_user, c_pass)
        } else {
            Err(first_err)
        }
    })
}

fn try_service(service: &str, c_user: &CString, c_pass: CString) -> Result<(), String> {
    let c_service = CString::new(service).map_err(|_| "Invalid PAM service".to_string())?;
    let mut state = ConvState {
        password: c_pass,
        last_error: None,
    };
    let conv = PamConv {
        conv: Some(pam_conv_callback),
        appdata_ptr: (&mut state as *mut ConvState).cast::<c_void>(),
    };

    let mut pamh: *mut PamHandle = ptr::null_mut();
    let start_rc = unsafe { pam_start(c_service.as_ptr(), c_user.as_ptr(), &conv, &mut pamh) };
    if start_rc != PAM_SUCCESS || pamh.is_null() {
        return Err(format!("PAM start failed ({start_rc})"));
    }

    let auth_rc = unsafe { pam_authenticate(pamh, 0) };
    let final_rc = if auth_rc == PAM_SUCCESS {
        let acct_rc = unsafe { pam_acct_mgmt(pamh, 0) };
        if acct_rc == PAM_SUCCESS {
            PAM_SUCCESS
        } else {
            acct_rc
        }
    } else {
        auth_rc
    };

    let err_msg = if final_rc != PAM_SUCCESS {
        state.last_error.clone().unwrap_or_else(|| {
            let ptr = unsafe { pam_strerror(pamh, final_rc) };
            if ptr.is_null() {
                "Wrong password".into()
            } else {
                let raw = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().to_string();
                if raw.to_ascii_lowercase().contains("authentication failure") {
                    "Wrong password".into()
                } else {
                    raw
                }
            }
        })
    } else {
        String::new()
    };

    unsafe {
        pam_end(pamh, final_rc);
    }

    if final_rc == PAM_SUCCESS {
        Ok(())
    } else {
        Err(err_msg)
    }
}

fn zeroize_string(s: &mut String) {
    // SAFETY: writing zeros to every byte leaves valid UTF-8 (all NULs) before clearing.
    unsafe {
        for b in s.as_bytes_mut() {
            ptr::write_volatile(b, 0);
        }
    }
    s.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_password_without_hitting_pam() {
        let err = authenticate("luxion", String::new()).unwrap_err();
        assert!(err.contains("password"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_empty_username() {
        let err = authenticate("  ", "secret".into()).unwrap_err();
        assert!(err.contains("username"), "unexpected error: {err}");
    }

    #[test]
    fn zeroize_clears_buffer() {
        let mut s = String::from("super-secret-123");
        zeroize_string(&mut s);
        assert!(s.is_empty());
    }
}
