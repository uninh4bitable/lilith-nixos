//! Who may unlock. PAM runs in a process of its own: a module that hangs or falls over takes only
//! that with it, and a question can be dropped without counting as a wrong answer, which is what
//! PAM makes of one that is refused.
use rustix::fd::BorrowedFd;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Something typed that nobody else is to read: one buffer that never moves, and is wiped.
pub struct Secret(Vec<u8>);

impl Secret {
    const MOST: usize = 1024;
    pub fn new() -> Self {
        Self(Vec::with_capacity(Self::MOST))
    }
    pub fn push(&mut self, c: char) {
        if self.0.len() + c.len_utf8() <= Self::MOST {
            let mut one = [0; 4];
            self.0.extend(c.encode_utf8(&mut one).as_bytes());
            wipe(&mut one);
        }
    }
    pub fn pop(&mut self) {
        // The bytes that go on a character are 10xxxxxx.
        while let Some(last) = self.0.last_mut() {
            let more = *last & 0xC0 == 0x80;
            *last = 0;
            self.0.pop();
            if !more {
                break;
            }
        }
    }
    pub fn clear(&mut self) {
        wipe(&mut self.0);
        self.0.clear();
    }
    pub fn count(&self) -> usize {
        self.0.iter().filter(|b| **b & 0xC0 != 0x80).count()
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}

fn wipe(bytes: &mut [u8]) {
    // SAFETY: writes zeros over a slice that is ours; unlike `fill`, it is never optimised away.
    unsafe { libc::explicit_bzero(bytes.as_mut_ptr().cast(), bytes.len()) }
}

#[derive(Debug, PartialEq)]
pub enum Word {
    Said(String),
    Prompt,
    Passed,
    Refused,
    /// No more tries with this service.
    Spent,
    /// The service cannot be used at all.
    Unusable,
    Broken(String),
}

pub struct Asked {
    child: Child,
    to: ChildStdin,
    from: ChildStdout,
    heard: Vec<u8>,
    /// It has given its verdict, or there will be none.
    over: bool,
}

impl Asked {
    pub fn new(dir: &Path, service: &str) -> std::io::Result<Self> {
        // By this name it is the program that runs, even if another has been installed over it.
        let mut child = Command::new("/proc/self/exe")
            .arg("unlock")
            .arg(dir)
            .arg(service)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        Ok(Self {
            child,
            to,
            from,
            heard: vec![],
            over: false,
        })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.from.as_fd()
    }

    pub fn answer(&mut self, secret: &mut Secret) {
        // One that is gone is noticed where it is read.
        let _ = self
            .to
            .write_all(&(secret.0.len() as u16).to_le_bytes())
            .and_then(|()| self.to.write_all(&secret.0));
        secret.clear();
    }

    /// What it has said, once `fd` is ready. The last word is a verdict.
    pub fn hear(&mut self) -> Vec<Word> {
        let mut new = [0; 4096];
        let n = self.from.read(&mut new).unwrap_or(0);
        self.heard.extend(&new[..n]);
        let mut words = vec![];
        while !self.over && self.heard.len() >= 3 {
            let end = 3 + usize::from(u16::from_le_bytes([self.heard[1], self.heard[2]]));
            if self.heard.len() < end {
                break;
            }
            let text = String::from_utf8_lossy(&self.heard[3..end])
                .trim()
                .to_string();
            words.push(match self.heard[0] {
                b'i' => Word::Said(text),
                b'?' => Word::Prompt,
                b'S' => Word::Passed,
                b'A' => Word::Refused,
                b'X' => Word::Spent,
                b'F' => Word::Unusable,
                _ => Word::Broken(text),
            });
            self.over = !matches!(words.last(), Some(Word::Said(_) | Word::Prompt));
            self.heard.drain(..end);
        }
        if n == 0 && !self.over {
            self.over = true;
            words.push(Word::Broken("PAM went away without an answer".into()));
        }
        words
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}
#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}
type Talk = extern "C" fn(c_int, *const *const Message, *mut *mut Response, *mut c_void) -> c_int;
#[repr(C)]
struct Conversation {
    talk: Talk,
    data: *mut c_void,
}

fn say(kind: u8, text: &[u8]) {
    let text = &text[..text.len().min(1000)];
    let mut out = vec![kind];
    out.extend((text.len() as u16).to_le_bytes());
    out.extend(text);
    if std::io::stdout()
        .write_all(&out)
        .and_then(|()| std::io::stdout().flush())
        .is_err()
    {
        gone();
    }
}

/// The lock screen is not there any more. PAM is not told: it would count it as a wrong password.
fn gone() -> ! {
    // SAFETY: ends the process without running anything else of it.
    unsafe { libc::_exit(1) }
}

extern "C" fn talk(
    n: c_int,
    messages: *const *const Message,
    out: *mut *mut Response,
    _: *mut c_void,
) -> c_int {
    const FAILED: c_int = 19;
    if !(1..=32).contains(&n) {
        return FAILED;
    }
    // SAFETY: PAM gives `n` messages and a place for the answers, which it frees with what they hold.
    unsafe {
        let answers = libc::calloc(n as usize, size_of::<Response>()).cast::<Response>();
        if answers.is_null() {
            return FAILED;
        }
        for i in 0..n as usize {
            let message = &**messages.add(i);
            let text = if message.text.is_null() {
                &[]
            } else {
                CStr::from_ptr(message.text).to_bytes()
            };
            if !matches!(message.style, 1 | 2) {
                say(b'i', text);
                continue;
            }
            say(b'?', text);
            // Read past the buffer that `Stdin` would keep a copy in.
            let mut input = std::mem::ManuallyDrop::new(
                <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(0),
            );
            let mut size = [0; 2];
            if input.read_exact(&mut size).is_err() {
                gone();
            }
            let size = usize::from(u16::from_le_bytes(size));
            let answer = libc::calloc(size + 1, 1).cast::<u8>();
            if answer.is_null()
                || input
                    .read_exact(std::slice::from_raw_parts_mut(answer, size))
                    .is_err()
            {
                gone();
            }
            (*answers.add(i)).text = answer.cast();
        }
        *out = answers;
    }
    0
}

/// The process that `Asked` starts: one question, one verdict.
pub fn serve(dir: &str, service: &str) -> ! {
    let (kind, text) = ask(dir, service);
    say(kind, text.as_bytes());
    std::process::exit(0)
}

fn ask(dir: &str, service: &str) -> (u8, String) {
    type Start = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        *const Conversation,
        *const c_char,
        *mut *mut c_void,
    ) -> c_int;
    type Step = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
    type Tell = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char;
    let (Ok(dir), Ok(service)) = (CString::new(dir), CString::new(service)) else {
        return (b'F', String::new());
    };
    // SAFETY: the types are those of security/pam_appl.h, and the handle is ended once.
    unsafe {
        // Opened here and not linked: the bar is the same program and has no use for it.
        let lib = libc::dlopen(c"libpam.so.0".as_ptr(), libc::RTLD_NOW);
        if lib.is_null() {
            return (b'F', "no libpam".into());
        }
        let find = |name: &CStr| libc::dlsym(lib, name.as_ptr());
        let found = [
            find(c"pam_start_confdir"),
            find(c"pam_authenticate"),
            find(c"pam_end"),
            find(c"pam_strerror"),
        ];
        if found.iter().any(|f| f.is_null()) {
            return (b'F', "libpam is too old".into());
        }
        let start = std::mem::transmute::<*mut c_void, Start>(found[0]);
        let (check, end) = (
            std::mem::transmute::<*mut c_void, Step>(found[1]),
            std::mem::transmute::<*mut c_void, Step>(found[2]),
        );
        let tell = std::mem::transmute::<*mut c_void, Tell>(found[3]);
        // Not from the environment, which says what it likes.
        let user = libc::getpwuid(libc::getuid());
        if user.is_null() {
            return (b'F', "no such user".into());
        }
        let user = CStr::from_ptr((*user).pw_name).to_owned();
        let conversation = Conversation {
            talk,
            data: std::ptr::null_mut(),
        };
        let mut pam = std::ptr::null_mut();
        if start(
            service.as_ptr(),
            user.as_ptr(),
            &conversation,
            dir.as_ptr(),
            &mut pam,
        ) != 0
            || pam.is_null()
        {
            return (b'F', String::new());
        }
        let result = check(pam, 0);
        let why = tell(pam, result);
        let why = if why.is_null() {
            String::new()
        } else {
            CStr::from_ptr(why).to_string_lossy().into_owned()
        };
        end(pam, result);
        match result {
            0 => (b'S', why),
            6 | 7 => (b'A', why),
            11 => (b'X', why),
            _ => (b'E', why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_goes_back_by_characters() {
        let mut s = Secret::new();
        "aña€".chars().for_each(|c| s.push(c));
        assert_eq!((s.count(), s.0.len()), (4, 7));
        s.pop();
        s.pop();
        s.pop();
        assert_eq!(s.0, b"a");
        s.clear();
        assert_eq!((s.count(), s.0.capacity()), (0, Secret::MOST));
        (0..2000).for_each(|_| s.push('ñ'));
        assert_eq!((s.0.len(), s.0.capacity()), (Secret::MOST, Secret::MOST));
    }
}
