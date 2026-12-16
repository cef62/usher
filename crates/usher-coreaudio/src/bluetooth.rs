//! Connect and Disconnect through IOBluetooth. The call blocks for up to about 15 s: never make it
//! on the main thread or the engine thread.

use std::fmt;

use objc2::msg_send;
use objc2::runtime::AnyClass;
use objc2_foundation::NSString;
use objc2_io_bluetooth::IOBluetoothDevice;
use usher_core::{BtAction, BtAddress};

// `AnyClass::get` only finds CBManager when its framework is loaded
#[link(name = "CoreBluetooth", kind = "framework")]
unsafe extern "C" {}

#[derive(Clone, PartialEq, Debug)]
pub enum LinkError {
    NoDevice,
    Denied,
    Status(i32),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NoDevice => f.write_str("device not paired"),
            LinkError::Denied => f.write_str("Bluetooth permission denied"),
            LinkError::Status(s) => write!(f, "IOReturn 0x{s:08x}"),
        }
    }
}

impl std::error::Error for LinkError {}

pub fn link(address: &BtAddress, action: BtAction) -> Result<(), LinkError> {
    let name = NSString::from_str(&address.dashed());
    // SAFETY: `name` is a live NSString, and the returned device is retained until the call ends.
    let status = unsafe {
        let device = IOBluetoothDevice::deviceWithAddressString(Some(&name));
        let device = device.ok_or(LinkError::NoDevice)?;
        match action {
            BtAction::Connect => device.openConnection(),
            BtAction::Disconnect => device.closeConnection(),
        }
    };
    match status {
        0 => Ok(()),
        // a denial returns the generic kIOReturnError: only the authorization tells it apart
        _ if denied() => Err(LinkError::Denied),
        s => Err(LinkError::Status(s)),
    }
}

/// `CBManagerAuthorization`: 1 is restricted, 2 is denied. Reading it never prompts.
fn denied() -> bool {
    let Some(manager) = AnyClass::get(c"CBManager") else {
        return false;
    };
    // SAFETY: `authorization` is a class property of CBManager since macOS 10.15 and returns an NSInteger.
    let authorization: isize = unsafe { msg_send![manager, authorization] };
    matches!(authorization, 1 | 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_read_as_the_row_shows_them() {
        assert_eq!(LinkError::NoDevice.to_string(), "device not paired");
        assert_eq!(
            LinkError::Status(0xe000_02d6_u32 as i32).to_string(),
            "IOReturn 0xe00002d6"
        );
    }

    #[test]
    fn the_authorization_class_is_linked() {
        assert!(AnyClass::get(c"CBManager").is_some());
    }
}
