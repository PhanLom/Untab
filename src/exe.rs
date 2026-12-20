//! Turns a copy of untab.exe into the program of one app by giving it the
//! app's icon and name. Task Manager, the taskbar and Explorer read both.

use crate::icon;
use std::{io, path::Path};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW},
};

const ICON: u16 = 3;
const GROUP_ICON: u16 = 14;
const VERSION: u16 = 16;
const ENGLISH: u16 = 0x0409;

fn resource_id(id: u16) -> PCWSTR {
    PCWSTR(id as usize as *const u16)
}

pub fn stamp(exe: &Path, name: &str, ico: &[u8]) -> io::Result<()> {
    let (group, images) =
        icon::to_resources(ico).ok_or_else(|| crate::config::invalid("invalid icon"))?;
    let version = version_resource(name);
    unsafe {
        let update = BeginUpdateResourceW(&HSTRING::from(exe), true)?;
        let set = |kind: u16, id: u16, data: &[u8]| {
            UpdateResourceW(
                update,
                resource_id(kind),
                resource_id(id),
                ENGLISH,
                Some(data.as_ptr().cast()),
                data.len() as u32,
            )
        };
        let result = images
            .iter()
            .try_for_each(|(id, image)| set(ICON, *id, image))
            .and_then(|()| set(GROUP_ICON, 1, &group))
            .and_then(|()| set(VERSION, 1, &version));
        EndUpdateResourceW(update, result.is_err())?;
        result?;
    }
    Ok(())
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// One node of a VS_VERSIONINFO tree. Every part starts at a multiple of 4.
fn node(key: &str, value_length: u16, is_text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut node = vec![0, 0];
    node.extend(value_length.to_le_bytes());
    node.extend(u16::from(is_text).to_le_bytes());
    node.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        node.resize(node.len().next_multiple_of(4), 0);
        node.extend(part);
    }
    let length = node.len() as u16;
    node[..2].copy_from_slice(&length.to_le_bytes());
    node
}

fn version_resource(name: &str) -> Vec<u8> {
    let part = |text: &str| text.parse::<u32>().unwrap_or(0);
    let high = part(env!("CARGO_PKG_VERSION_MAJOR")) << 16 | part(env!("CARGO_PKG_VERSION_MINOR"));
    let low = part(env!("CARGO_PKG_VERSION_PATCH")) << 16;
    let fixed: Vec<u8> =
        [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
    let strings: Vec<Vec<u8>> = [
        ("FileDescription", name),
        ("ProductName", name),
        ("FileVersion", env!("CARGO_PKG_VERSION")),
        ("ProductVersion", env!("CARGO_PKG_VERSION")),
        ("Comments", "Made with Untab"),
    ]
    .iter()
    .map(|(key, value)| {
        let value = wide(value);
        node(key, value.len() as u16 / 2, true, &value, &[])
    })
    .collect();
    let table = node("040904B0", 0, true, &[], &strings);
    let translation = node("Translation", 4, false, &[9, 4, 0xB0, 4], &[]);
    node(
        "VS_VERSION_INFO",
        fixed.len() as u16,
        false,
        &fixed,
        &[node("StringFileInfo", 0, true, &[], &[table]), node("VarFileInfo", 0, true, &[], &[translation])],
    )
}
