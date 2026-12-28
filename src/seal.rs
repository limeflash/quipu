//! Authenticated encryption for what leaves the machine (docs/DESIGN.md
//! §7.2): AES-256-GCM, done by the operating system. Nothing here is
//! cryptography; it is the calls into CommonCrypto on macOS, OpenSSL on Linux,
//! and BCrypt on Windows, and the checks around them.
//!
//! - A sealed text is the ciphertext followed by the 16-byte tag.
//! - Before the first use in a process the library is given a published
//!   test vector. If it answers anything else, every call fails: a changed
//!   OS library stops sync, it does not corrupt it.
//! - On macOS the two functions used are exported by `libcommonCrypto` but
//!   declared in no public header (§7.2, variant A). They are looked up by
//!   name at run time, so a system without them gives [`Error::Unavailable`]
//!   and not a program that fails to start.
//! - On Linux libcrypto is loaded at run time so it may be absent at startup.
//! - On any other system there is no encryption, and so no sync.

use std::fmt;
use std::sync::OnceLock;

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    /// This system has no AES-GCM this program can reach.
    #[cfg_attr(windows, allow(dead_code))] // BCrypt is always there
    Unavailable,
    /// The library did not give the published answer to the published
    /// question, so nothing it says is used.
    SelfTest,
    /// The library refused the call; its own status code.
    Library(i64),
    /// The text was not sealed with this key, nonce and associated data,
    /// or was changed since.
    NotAuthentic,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Unavailable => {
                write!(f, "this system offers no AES-GCM that Quipu can use")
            }
            Error::SelfTest => write!(
                f,
                "the system's AES-GCM failed its known-answer test; nothing was encrypted"
            ),
            Error::Library(code) => write!(f, "the system's AES-GCM refused the call ({code})"),
            Error::NotAuthentic => write!(
                f,
                "not sealed with this key, or changed since it was sealed"
            ),
        }
    }
}

/// `plain` encrypted under `key` and `nonce`, bound to `aad`: the ciphertext,
/// then the tag. A nonce must never be used twice with one key.
pub fn seal(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    ready()?;
    os::seal(key, nonce, aad, plain)
}

/// The plain text of `sealed`, or [`Error::NotAuthentic`].
pub fn open(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Vec<u8>, Error> {
    ready()?;
    os::open(key, nonce, aad, sealed)
}

/// Bytes from the operating system's generator: keys and nonces.
pub fn random(out: &mut [u8]) -> Result<(), Error> {
    os::random(out)
}

/// Test case 16 of the GCM specification (McGrew and Viega, "The
/// Galois/Counter Mode of Operation", appendix B): a 256-bit key, a 96-bit
/// nonce, associated data, and a text that does not end on a block.
const KAT_KEY: [u8; KEY_LEN] = [
    0xfe, 0xff, 0xe9, 0x92, 0x86, 0x65, 0x73, 0x1c, 0x6d, 0x6a, 0x8f, 0x94, 0x67, 0x30, 0x83, 0x08,
    0xfe, 0xff, 0xe9, 0x92, 0x86, 0x65, 0x73, 0x1c, 0x6d, 0x6a, 0x8f, 0x94, 0x67, 0x30, 0x83, 0x08,
];
const KAT_NONCE: [u8; NONCE_LEN] = [
    0xca, 0xfe, 0xba, 0xbe, 0xfa, 0xce, 0xdb, 0xad, 0xde, 0xca, 0xf8, 0x88,
];
const KAT_AAD: [u8; 20] = [
    0xfe, 0xed, 0xfa, 0xce, 0xde, 0xad, 0xbe, 0xef, 0xfe, 0xed, 0xfa, 0xce, 0xde, 0xad, 0xbe, 0xef,
    0xab, 0xad, 0xda, 0xd2,
];
const KAT_PLAIN: [u8; 60] = [
    0xd9, 0x31, 0x32, 0x25, 0xf8, 0x84, 0x06, 0xe5, 0xa5, 0x59, 0x09, 0xc5, 0xaf, 0xf5, 0x26, 0x9a,
    0x86, 0xa7, 0xa9, 0x53, 0x15, 0x34, 0xf7, 0xda, 0x2e, 0x4c, 0x30, 0x3d, 0x8a, 0x31, 0x8a, 0x72,
    0x1c, 0x3c, 0x0c, 0x95, 0x95, 0x68, 0x09, 0x53, 0x2f, 0xcf, 0x0e, 0x24, 0x49, 0xa6, 0xb5, 0x25,
    0xb1, 0x6a, 0xed, 0xf5, 0xaa, 0x0d, 0xe6, 0x57, 0xba, 0x63, 0x7b, 0x39,
];
const KAT_SEALED: [u8; 76] = [
    0x52, 0x2d, 0xc1, 0xf0, 0x99, 0x56, 0x7d, 0x07, 0xf4, 0x7f, 0x37, 0xa3, 0x2a, 0x84, 0x42, 0x7d,
    0x64, 0x3a, 0x8c, 0xdc, 0xbf, 0xe5, 0xc0, 0xc9, 0x75, 0x98, 0xa2, 0xbd, 0x25, 0x55, 0xd1, 0xaa,
    0x8c, 0xb0, 0x8e, 0x48, 0x59, 0x0d, 0xbb, 0x3d, 0xa7, 0xb0, 0x8b, 0x10, 0x56, 0x82, 0x88, 0x38,
    0xc5, 0xf6, 0x1e, 0x63, 0x93, 0xba, 0x7a, 0x0a, 0xbc, 0xc9, 0xf6, 0x62, 0x76, 0xfc, 0x6e, 0xce,
    0x0f, 0x4e, 0x17, 0x68, 0xcd, 0xdf, 0x88, 0x53, 0xbb, 0x2d, 0x55, 0x1b,
];

/// Whether the library may be used: asked once per process.
fn ready() -> Result<(), Error> {
    static CHECKED: OnceLock<Result<(), Error>> = OnceLock::new();
    *CHECKED.get_or_init(self_test)
}

/// The library must seal the published text to the published bytes, open
/// them again, and refuse them with one bit changed.
fn self_test() -> Result<(), Error> {
    let sealed = os::seal(&KAT_KEY, &KAT_NONCE, &KAT_AAD, &KAT_PLAIN)?;
    if sealed != KAT_SEALED {
        return Err(Error::SelfTest);
    }
    if os::open(&KAT_KEY, &KAT_NONCE, &KAT_AAD, &KAT_SEALED)? != KAT_PLAIN {
        return Err(Error::SelfTest);
    }
    let mut changed = KAT_SEALED;
    changed[0] ^= 1;
    match os::open(&KAT_KEY, &KAT_NONCE, &KAT_AAD, &changed) {
        Err(Error::NotAuthentic) => Ok(()),
        _ => Err(Error::SelfTest),
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::{Error, KEY_LEN, NONCE_LEN, TAG_LEN};
    use core::ffi::{c_char, c_void};
    use std::sync::OnceLock;

    /// `CCCryptorGCMOneshotEncrypt` and `…Decrypt` share this shape: the
    /// algorithm, the key, the nonce, the associated data, the input, the
    /// output, the tag (written by one, read by the other).
    type Oneshot = unsafe extern "C" fn(
        alg: u32,
        key: *const c_void,
        key_len: usize,
        iv: *const c_void,
        iv_len: usize,
        aad: *const c_void,
        aad_len: usize,
        input: *const c_void,
        input_len: usize,
        output: *mut c_void,
        tag: *mut c_void,
        tag_len: usize,
    ) -> i32;

    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn CCRandomGenerateBytes(bytes: *mut c_void, count: usize) -> i32;
    }

    /// `RTLD_DEFAULT` on macOS: search every image already loaded.
    /// libcommonCrypto is part of libSystem, which every program has.
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const AES: u32 = 0;

    fn functions() -> Option<(Oneshot, Oneshot)> {
        static FOUND: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let (seal, open) = (*FOUND.get_or_init(|| {
            let find =
                |name: &'static [u8]| unsafe { dlsym(RTLD_DEFAULT, name.as_ptr().cast()) as usize };
            let seal = find(b"CCCryptorGCMOneshotEncrypt\0");
            let open = find(b"CCCryptorGCMOneshotDecrypt\0");
            (seal != 0 && open != 0).then_some((seal, open))
        }))?;
        // The addresses came from the system's own loader for these names.
        unsafe {
            Some((
                std::mem::transmute::<usize, Oneshot>(seal),
                std::mem::transmute::<usize, Oneshot>(open),
            ))
        }
    }

    pub fn seal(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        plain: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let (encrypt, _) = functions().ok_or(Error::Unavailable)?;
        let mut out = vec![0u8; plain.len() + TAG_LEN];
        let (body, tag) = out.split_at_mut(plain.len());
        let status = unsafe {
            encrypt(
                AES,
                key.as_ptr().cast(),
                KEY_LEN,
                nonce.as_ptr().cast(),
                NONCE_LEN,
                aad.as_ptr().cast(),
                aad.len(),
                plain.as_ptr().cast(),
                plain.len(),
                body.as_mut_ptr().cast(),
                tag.as_mut_ptr().cast(),
                TAG_LEN,
            )
        };
        if status != 0 {
            return Err(Error::Library(status.into()));
        }
        Ok(out)
    }

    pub fn open(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        sealed: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let (_, decrypt) = functions().ok_or(Error::Unavailable)?;
        let Some(len) = sealed.len().checked_sub(TAG_LEN) else {
            return Err(Error::NotAuthentic);
        };
        let (body, tag) = sealed.split_at(len);
        let mut out = vec![0u8; len];
        // The tag is only read by this call; the shared shape wants `*mut`.
        let mut tag = <[u8; TAG_LEN]>::try_from(tag).map_err(|_| Error::NotAuthentic)?;
        let status = unsafe {
            decrypt(
                AES,
                key.as_ptr().cast(),
                KEY_LEN,
                nonce.as_ptr().cast(),
                NONCE_LEN,
                aad.as_ptr().cast(),
                aad.len(),
                body.as_ptr().cast(),
                len,
                out.as_mut_ptr().cast(),
                tag.as_mut_ptr().cast(),
                TAG_LEN,
            )
        };
        // Any refusal to open is treated as a text that is not authentic;
        // what the library wrote before refusing is not returned.
        if status != 0 {
            return Err(Error::NotAuthentic);
        }
        Ok(out)
    }

    pub fn random(out: &mut [u8]) -> Result<(), Error> {
        match unsafe { CCRandomGenerateBytes(out.as_mut_ptr().cast(), out.len()) } {
            0 => Ok(()),
            status => Err(Error::Library(status.into())),
        }
    }
}

#[cfg(windows)]
mod os {
    use super::{Error, KEY_LEN, NONCE_LEN, TAG_LEN};
    use core::ffi::c_void;

    type Handle = *mut c_void;

    /// `BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO`, version 1.
    #[repr(C)]
    struct ModeInfo {
        size: u32,
        version: u32,
        nonce: *mut u8,
        nonce_len: u32,
        aad: *mut u8,
        aad_len: u32,
        tag: *mut u8,
        tag_len: u32,
        mac_context: *mut u8,
        mac_context_len: u32,
        aad_done: u32,
        data_done: u64,
        flags: u32,
    }

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptOpenAlgorithmProvider(
            algorithm: *mut Handle,
            id: *const u16,
            implementation: *const u16,
            flags: u32,
        ) -> i32;
        fn BCryptCloseAlgorithmProvider(algorithm: Handle, flags: u32) -> i32;
        fn BCryptSetProperty(
            object: Handle,
            property: *const u16,
            input: *const u8,
            input_len: u32,
            flags: u32,
        ) -> i32;
        fn BCryptGenerateSymmetricKey(
            algorithm: Handle,
            key: *mut Handle,
            key_object: *mut u8,
            key_object_len: u32,
            secret: *const u8,
            secret_len: u32,
            flags: u32,
        ) -> i32;
        fn BCryptDestroyKey(key: Handle) -> i32;
        fn BCryptEncrypt(
            key: Handle,
            input: *const u8,
            input_len: u32,
            padding_info: *mut c_void,
            iv: *mut u8,
            iv_len: u32,
            output: *mut u8,
            output_len: u32,
            written: *mut u32,
            flags: u32,
        ) -> i32;
        fn BCryptDecrypt(
            key: Handle,
            input: *const u8,
            input_len: u32,
            padding_info: *mut c_void,
            iv: *mut u8,
            iv_len: u32,
            output: *mut u8,
            output_len: u32,
            written: *mut u32,
            flags: u32,
        ) -> i32;
        fn BCryptGenRandom(algorithm: Handle, buffer: *mut u8, len: u32, flags: u32) -> i32;
    }

    const USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    /// `STATUS_AUTH_TAG_MISMATCH`.
    const TAG_MISMATCH: i32 = 0xC000_A002_u32 as i32;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// An AES key in GCM mode, closed when dropped.
    struct Key {
        algorithm: Handle,
        key: Handle,
    }

    impl Key {
        fn new(secret: &[u8; KEY_LEN]) -> Result<Key, Error> {
            let fail = |status: i32| Error::Library(status.into());
            let mut algorithm: Handle = std::ptr::null_mut();
            let status = unsafe {
                BCryptOpenAlgorithmProvider(
                    &mut algorithm,
                    wide("AES").as_ptr(),
                    std::ptr::null(),
                    0,
                )
            };
            if status != 0 {
                return Err(fail(status));
            }
            let mut made = Key {
                algorithm,
                key: std::ptr::null_mut(),
            };
            let mode = wide("ChainingModeGCM");
            let status = unsafe {
                BCryptSetProperty(
                    algorithm,
                    wide("ChainingMode").as_ptr(),
                    mode.as_ptr().cast(),
                    (mode.len() * 2) as u32,
                    0,
                )
            };
            if status != 0 {
                return Err(fail(status));
            }
            let status = unsafe {
                BCryptGenerateSymmetricKey(
                    algorithm,
                    &mut made.key,
                    std::ptr::null_mut(),
                    0,
                    secret.as_ptr(),
                    KEY_LEN as u32,
                    0,
                )
            };
            if status != 0 {
                return Err(fail(status));
            }
            Ok(made)
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                if !self.key.is_null() {
                    BCryptDestroyKey(self.key);
                }
                BCryptCloseAlgorithmProvider(self.algorithm, 0);
            }
        }
    }

    fn info(nonce: &mut [u8; NONCE_LEN], aad: &[u8], tag: &mut [u8; TAG_LEN]) -> ModeInfo {
        ModeInfo {
            size: std::mem::size_of::<ModeInfo>() as u32,
            version: 1,
            nonce: nonce.as_mut_ptr(),
            nonce_len: NONCE_LEN as u32,
            // Only read by the library; the structure wants `*mut`.
            aad: aad.as_ptr().cast_mut(),
            aad_len: aad.len() as u32,
            tag: tag.as_mut_ptr(),
            tag_len: TAG_LEN as u32,
            mac_context: std::ptr::null_mut(),
            mac_context_len: 0,
            aad_done: 0,
            data_done: 0,
            flags: 0,
        }
    }

    pub fn seal(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        plain: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let key = Key::new(key)?;
        let (mut nonce, mut tag) = (*nonce, [0u8; TAG_LEN]);
        let mut info = info(&mut nonce, aad, &mut tag);
        let mut out = vec![0u8; plain.len()];
        let mut written = 0u32;
        let status = unsafe {
            BCryptEncrypt(
                key.key,
                plain.as_ptr(),
                plain.len() as u32,
                (&raw mut info).cast(),
                std::ptr::null_mut(),
                0,
                out.as_mut_ptr(),
                out.len() as u32,
                &mut written,
                0,
            )
        };
        if status != 0 || written as usize != plain.len() {
            return Err(Error::Library(status.into()));
        }
        out.extend_from_slice(&tag);
        Ok(out)
    }

    pub fn open(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        sealed: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let Some(len) = sealed.len().checked_sub(TAG_LEN) else {
            return Err(Error::NotAuthentic);
        };
        let (body, tag) = sealed.split_at(len);
        let mut tag = <[u8; TAG_LEN]>::try_from(tag).map_err(|_| Error::NotAuthentic)?;
        let key = Key::new(key)?;
        let mut nonce = *nonce;
        let mut info = info(&mut nonce, aad, &mut tag);
        let mut out = vec![0u8; len];
        let mut written = 0u32;
        let status = unsafe {
            BCryptDecrypt(
                key.key,
                body.as_ptr(),
                len as u32,
                (&raw mut info).cast(),
                std::ptr::null_mut(),
                0,
                out.as_mut_ptr(),
                out.len() as u32,
                &mut written,
                0,
            )
        };
        match status {
            0 if written as usize == len => Ok(out),
            TAG_MISMATCH => Err(Error::NotAuthentic),
            other => Err(Error::Library(other.into())),
        }
    }

    pub fn random(out: &mut [u8]) -> Result<(), Error> {
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                out.as_mut_ptr(),
                out.len() as u32,
                USE_SYSTEM_PREFERRED_RNG,
            )
        };
        match status {
            0 => Ok(()),
            status => Err(Error::Library(status.into())),
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::{Error, KEY_LEN, NONCE_LEN, TAG_LEN};
    use std::ffi::{c_char, c_int, c_void};
    use std::io::Read;
    use std::ptr;
    use std::sync::OnceLock;

    type Init = unsafe extern "C" fn(
        *mut c_void,
        *const c_void,
        *mut c_void,
        *const u8,
        *const u8,
    ) -> c_int;
    type Update = unsafe extern "C" fn(*mut c_void, *mut u8, *mut c_int, *const u8, c_int) -> c_int;
    type Final = unsafe extern "C" fn(*mut c_void, *mut u8, *mut c_int) -> c_int;

    // SAFETY: These declarations match the dynamic loader's public C interface.
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    struct Functions {
        new: unsafe extern "C" fn() -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
        cipher: unsafe extern "C" fn() -> *const c_void,
        encrypt_init: Init,
        encrypt_update: Update,
        encrypt_final: Final,
        decrypt_init: Init,
        decrypt_update: Update,
        decrypt_final: Final,
        ctrl: unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut c_void) -> c_int,
    }

    fn functions() -> Result<&'static Functions, Error> {
        static FOUND: OnceLock<Option<Functions>> = OnceLock::new();
        FOUND
            .get_or_init(|| {
                // SAFETY: The names are terminated and the library stays loaded for the process lifetime.
                let handle = unsafe {
                    let mut handle = dlopen(c"libcrypto.so.3".as_ptr(), 2);
                    if handle.is_null() {
                        handle = dlopen(c"libcrypto.so.1.1".as_ptr(), 2);
                    }
                    handle
                };
                if handle.is_null() {
                    return None;
                }
                macro_rules! symbol {
                ($name:literal, $ty:ty) => {{
                    // SAFETY: The handle is live and each name identifies the stated OpenSSL function.
                    let address = unsafe { dlsym(handle, concat!($name, "\0").as_ptr().cast()) };
                    if address.is_null() {
                        return None;
                    }
                    // SAFETY: POSIX permits converting a dlsym result to its matching function pointer.
                    unsafe { std::mem::transmute::<*mut c_void, $ty>(address) }
                }};
            }
                Some(Functions {
                    new: symbol!("EVP_CIPHER_CTX_new", unsafe extern "C" fn() -> *mut c_void),
                    free: symbol!("EVP_CIPHER_CTX_free", unsafe extern "C" fn(*mut c_void)),
                    cipher: symbol!("EVP_aes_256_gcm", unsafe extern "C" fn() -> *const c_void),
                    encrypt_init: symbol!("EVP_EncryptInit_ex", Init),
                    encrypt_update: symbol!("EVP_EncryptUpdate", Update),
                    encrypt_final: symbol!("EVP_EncryptFinal_ex", Final),
                    decrypt_init: symbol!("EVP_DecryptInit_ex", Init),
                    decrypt_update: symbol!("EVP_DecryptUpdate", Update),
                    decrypt_final: symbol!("EVP_DecryptFinal_ex", Final),
                    ctrl: symbol!(
                        "EVP_CIPHER_CTX_ctrl",
                        unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut c_void) -> c_int
                    ),
                })
            })
            .as_ref()
            .ok_or(Error::Unavailable)
    }

    struct Context {
        ptr: *mut c_void,
        functions: &'static Functions,
    }

    impl Drop for Context {
        fn drop(&mut self) {
            // SAFETY: The context was created by this library and is freed exactly once.
            unsafe { (self.functions.free)(self.ptr) }
        }
    }

    fn check(status: c_int) -> Result<(), Error> {
        if status == 1 {
            Ok(())
        } else {
            Err(Error::Library(status.into()))
        }
    }

    fn context(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        encrypt: bool,
    ) -> Result<Context, Error> {
        let functions = functions()?;
        // SAFETY: The loaded constructor takes no arguments.
        let ptr = unsafe { (functions.new)() };
        if ptr.is_null() {
            return Err(Error::Library(-1));
        }
        let context = Context { ptr, functions };
        let init = if encrypt {
            functions.encrypt_init
        } else {
            functions.decrypt_init
        };
        // SAFETY: The context is live; the cipher is supplied by the same library.
        check(unsafe {
            init(
                ptr,
                (functions.cipher)(),
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
            )
        })?;
        // SAFETY: The context is initialized and the IV length fits in c_int.
        check(unsafe { (functions.ctrl)(ptr, 0x9, NONCE_LEN as c_int, ptr::null_mut()) })?;
        // SAFETY: Key and nonce have the lengths required by AES-256-GCM.
        check(unsafe {
            init(
                ptr,
                ptr::null(),
                ptr::null_mut(),
                key.as_ptr(),
                nonce.as_ptr(),
            )
        })?;
        Ok(context)
    }

    fn update(
        context: &Context,
        input: &[u8],
        output: Option<&mut [u8]>,
        encrypt: bool,
    ) -> Result<usize, Error> {
        let update = if encrypt {
            context.functions.encrypt_update
        } else {
            context.functions.decrypt_update
        };
        let mut output = output;
        let mut total = 0;
        for chunk in input.chunks(1 << 30) {
            let mut written = 0;
            let out = match output.as_deref_mut() {
                Some(out) => out[total..].as_mut_ptr(),
                None => ptr::null_mut(),
            };
            // SAFETY: Each chunk fits in c_int and the output has room for the GCM input.
            check(unsafe {
                update(
                    context.ptr,
                    out,
                    &mut written,
                    chunk.as_ptr(),
                    chunk.len() as c_int,
                )
            })?;
            if output.is_some() {
                if written < 0 || written as usize != chunk.len() {
                    return Err(Error::Library(-1));
                }
                total += written as usize;
            }
        }
        Ok(total)
    }

    pub fn seal(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        plain: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let context = context(key, nonce, true)?;
        update(&context, aad, None, true)?;
        let mut out = vec![0; plain.len() + TAG_LEN];
        let written = update(&context, plain, Some(&mut out[..plain.len()]), true)?;
        let mut final_len = 0;
        // SAFETY: The output has spare tag space for finalization and the context is live.
        check(unsafe {
            (context.functions.encrypt_final)(
                context.ptr,
                out[written..].as_mut_ptr(),
                &mut final_len,
            )
        })?;
        if final_len != 0 {
            return Err(Error::Library(-1));
        }
        // SAFETY: The tag destination has TAG_LEN writable bytes after the ciphertext.
        check(unsafe {
            (context.functions.ctrl)(
                context.ptr,
                0x10,
                TAG_LEN as c_int,
                out[plain.len()..].as_mut_ptr().cast(),
            )
        })?;
        Ok(out)
    }

    pub fn open(
        key: &[u8; KEY_LEN],
        nonce: &[u8; NONCE_LEN],
        aad: &[u8],
        sealed: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let len = sealed
            .len()
            .checked_sub(TAG_LEN)
            .ok_or(Error::NotAuthentic)?;
        let (body, tag) = sealed.split_at(len);
        let context = context(key, nonce, false)?;
        update(&context, aad, None, false)?;
        // The extra space also gives finalization a valid destination for empty text.
        let mut out = vec![0; len + TAG_LEN];
        let written = update(&context, body, Some(&mut out[..len]), false)?;
        let mut tag = <[u8; TAG_LEN]>::try_from(tag).map_err(|_| Error::NotAuthentic)?;
        // SAFETY: The tag is writable and has the exact length required by the control call.
        check(unsafe {
            (context.functions.ctrl)(context.ptr, 0x11, TAG_LEN as c_int, tag.as_mut_ptr().cast())
        })?;
        let mut final_len = 0;
        // SAFETY: The context is live and the output has spare space for finalization.
        let status = unsafe {
            (context.functions.decrypt_final)(
                context.ptr,
                out[written..].as_mut_ptr(),
                &mut final_len,
            )
        };
        if status != 1 {
            return Err(Error::NotAuthentic);
        }
        if final_len != 0 {
            return Err(Error::Library(-1));
        }
        out.truncate(len);
        Ok(out)
    }

    pub fn random(out: &mut [u8]) -> Result<(), Error> {
        std::fs::File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(out))
            .map_err(|error| Error::Library(error.raw_os_error().unwrap_or(-1).into()))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod os {
    use super::{Error, KEY_LEN, NONCE_LEN};

    pub fn seal(
        _key: &[u8; KEY_LEN],
        _nonce: &[u8; NONCE_LEN],
        _aad: &[u8],
        _plain: &[u8],
    ) -> Result<Vec<u8>, Error> {
        Err(Error::Unavailable)
    }

    pub fn open(
        _key: &[u8; KEY_LEN],
        _nonce: &[u8; NONCE_LEN],
        _aad: &[u8],
        _sealed: &[u8],
    ) -> Result<Vec<u8>, Error> {
        Err(Error::Unavailable)
    }

    pub fn random(_out: &mut [u8]) -> Result<(), Error> {
        Err(Error::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn the_system_gives_the_published_answers() {
        // Test case 14 of the same appendix: a zero key, a zero nonce and
        // one zero block, no associated data.
        let sealed = seal(&[0; KEY_LEN], &[0; NONCE_LEN], &[], &[0; 16]).unwrap();
        assert_eq!(
            hex(&sealed),
            "cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919"
        );
        // Test case 13: nothing to encrypt, so the answer is the tag alone.
        let empty = seal(&[0; KEY_LEN], &[0; NONCE_LEN], &[], &[]).unwrap();
        assert_eq!(hex(&empty), "530f8afbc74536b9a963b4f1c4cb738b");
        assert_eq!(self_test(), Ok(()));
        assert_eq!(
            seal(&KAT_KEY, &KAT_NONCE, &KAT_AAD, &KAT_PLAIN).unwrap(),
            KAT_SEALED
        );
    }

    #[test]
    fn a_sealed_text_opens_only_as_it_was_sealed() {
        let (mut key, mut nonce) = ([0u8; KEY_LEN], [0u8; NONCE_LEN]);
        random(&mut key).unwrap();
        random(&mut nonce).unwrap();
        let plain = "запись и её текст, 1 MiB of it would be the same".as_bytes();
        let sealed = seal(&key, &nonce, b"space/machine/7", plain).unwrap();
        assert_eq!(sealed.len(), plain.len() + TAG_LEN);
        assert_ne!(&sealed[..plain.len()], plain);
        assert_eq!(
            open(&key, &nonce, b"space/machine/7", &sealed).unwrap(),
            plain
        );

        let refused = Err(Error::NotAuthentic);
        // Another header: a pack renamed or moved to another space.
        assert_eq!(open(&key, &nonce, b"space/machine/8", &sealed), refused);
        // Any bit of the text or of the tag.
        for at in [0, plain.len() / 2, plain.len(), sealed.len() - 1] {
            let mut changed = sealed.clone();
            changed[at] ^= 0x40;
            assert_eq!(
                open(&key, &nonce, b"space/machine/7", &changed),
                refused,
                "{at}"
            );
        }
        let mut other_key = key;
        other_key[31] ^= 1;
        assert_eq!(
            open(&other_key, &nonce, b"space/machine/7", &sealed),
            refused
        );
        let mut other_nonce = nonce;
        other_nonce[0] ^= 1;
        assert_eq!(
            open(&key, &other_nonce, b"space/machine/7", &sealed),
            refused
        );
        // Cut short, down to nothing.
        assert_eq!(
            open(
                &key,
                &nonce,
                b"space/machine/7",
                &sealed[..sealed.len() - 1]
            ),
            refused
        );
        assert_eq!(
            open(&key, &nonce, b"space/machine/7", &sealed[..TAG_LEN - 1]),
            refused
        );
        assert_eq!(open(&key, &nonce, b"space/machine/7", &[]), refused);
    }

    #[test]
    fn the_generator_gives_different_bytes_each_time() {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        random(&mut a).unwrap();
        random(&mut b).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 32]);
    }

    #[test]
    fn a_megabyte_seals_and_opens() {
        let plain: Vec<u8> = (0..1_048_576u32).map(|i| (i * 31 % 251) as u8).collect();
        let (key, nonce) = ([7u8; KEY_LEN], [9u8; NONCE_LEN]);
        let sealed = seal(&key, &nonce, &[], &plain).unwrap();
        assert_eq!(open(&key, &nonce, &[], &sealed).unwrap(), plain);
    }
}
