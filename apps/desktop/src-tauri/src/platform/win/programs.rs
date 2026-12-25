//! Which program a connection to this computer comes from, and whether the user has it in front.

use std::collections::HashMap;

use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, HWND, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow,
    ShowWindow,
};

use super::apps::{stands_alone, top_level_windows};

/// How far up the tree of processes a window is looked for.
const MAX_ANCESTORS: usize = 16;

/// The program at the other end of a connection from port `from` to port `to` on this computer:
/// the connected process, or the nearest one it was started by, that has a window. For a command
/// line program that is the terminal or the editor it runs in.
pub fn program_behind(from: u16, to: u16) -> Option<u32> {
    // SAFETY: no arguments.
    let shell = process_of(unsafe { GetShellWindow() });
    let parents = parents();
    let mut pid = owner_of_connection(from, to)?;
    for _ in 0..MAX_ANCESTORS {
        // Explorer starts most programs; its windows say nothing about them.
        if Some(pid) == shell {
            return None;
        }
        if visible_window(pid).is_some() {
            return Some(pid);
        }
        pid = *parents.get(&pid)?;
    }
    None
}

/// The process whose window is in front.
pub fn front_program() -> Option<u32> {
    // SAFETY: no arguments; without a window in front the handle is null.
    process_of(unsafe { GetForegroundWindow() })
}

/// Brings the program's window to the front. False when it has none any more.
pub fn bring_to_front(pid: u32) -> bool {
    let Some(hwnd) = visible_window(pid) else { return false };
    // SAFETY: the window was just found; if it closes meanwhile the calls fail.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        // Allowed when Lizun received the click that asked for it.
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

/// The window of the process that the user used last, minimized or not. Apps such as Claude draw
/// their own frame, so unlike `main_windows` this does not ask for the usual one.
fn visible_window(pid: u32) -> Option<HWND> {
    // SAFETY: a plain query on a window handle.
    top_level_windows(pid).into_iter().find(|&hwnd| unsafe { IsWindowVisible(hwnd) }.as_bool() && stands_alone(hwnd))
}

fn process_of(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: `pid` is writable; for an invalid window it stays 0.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// The parent of every running process.
fn parents() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    // SAFETY: the snapshot handle is closed below; the entry is a valid, sized structure.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return parents };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    parents
}

/// The process that opened the connection from port `from` to port `to`.
fn owner_of_connection(from: u16, to: u16) -> Option<u32> {
    // In 32-bit units, which is how the table is aligned.
    let mut table: Vec<u32> = Vec::new();
    // The table can grow between the call that tells its size and the one that reads it.
    for _ in 0..5 {
        let mut size = (table.len() * size_of::<u32>()) as u32;
        let buffer = (!table.is_empty()).then_some(table.as_mut_ptr().cast());
        // SAFETY: `size` is the size of the buffer in bytes.
        let result = unsafe {
            GetExtendedTcpTable(buffer, &mut size, false, u32::from(AF_INET.0), TCP_TABLE_OWNER_PID_CONNECTIONS, 0)
        };
        if result == ERROR_INSUFFICIENT_BUFFER.0 || (result == NO_ERROR.0 && table.is_empty()) {
            table = vec![0; size as usize / size_of::<u32>() + 64];
            continue;
        }
        if result != NO_ERROR.0 {
            return None;
        }
        let header = table.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        // SAFETY: the call filled the buffer with a table of that many rows, all 32-bit numbers.
        let rows: &[MIB_TCPROW_OWNER_PID] =
            unsafe { std::slice::from_raw_parts((&raw const (*header).table).cast(), (*header).dwNumEntries as usize) };
        // Ports are in network byte order in the lower half.
        let port = |value: u32| u16::from_be(value as u16);
        return rows
            .iter()
            .find(|row| port(row.dwLocalPort) == from && port(row.dwRemotePort) == to)
            .map(|row| row.dwOwningPid);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};

    use super::*;

    #[test]
    fn finds_the_process_behind_a_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap().port();
        let client = TcpStream::connect(("127.0.0.1", to)).unwrap();
        let from = client.local_addr().unwrap().port();
        let _server = listener.accept().unwrap();
        assert_eq!(owner_of_connection(from, to), Some(std::process::id()));
        assert_eq!(owner_of_connection(from, to.wrapping_add(1)), None);
        assert!(parents().contains_key(&std::process::id()));
    }
}
