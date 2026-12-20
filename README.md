# SigmaOS-driver-framework

Driver registration and device matching framework for SigmaOS.

- `DriverFramework` — registry with register/bind/unbind/suspend/remove
- `Driver::match_score` — compatible-ID matching with suffix fallback
- `DriverState` — Registered → Bound → Suspended → Removed lifecycle
- `Device` — compatible-string list from firmware/ACPI/DT

## Usage

```rust
use sigmaos_driver_framework::{Device, Driver, DriverFramework};

let mut fw = DriverFramework::new();
fw.register(Driver::new("nvme", &["pci8086,7d0b"]))?;
let dev = Device { id: "0000:00:1f.0".into(),
                    compatible: vec!["pci8086,7d0b".into()] };
fw.bind("nvme", &dev)?;
```

## Build & Test

```sh
cargo build
cargo test
cargo clippy
cargo fmt
```

## See Also

- [SigmaOS-sigma-drivers](https://github.com/AaryanSinghChauhan09/SigmaOS-sigma-drivers) — driver collection
- [SigmaOS-interrupt](https://github.com/AaryanSinghChauhan09/SigmaOS-interrupt) — interrupt handling
