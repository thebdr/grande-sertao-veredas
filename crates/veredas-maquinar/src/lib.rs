//! veredas-maquinar: the bench of Veredas 2.
//!
//! Simulated hardware on the real wire, by configuration, so every consumer meets its plant on a
//! bench before it meets the plant (`docs/maquinar-plan.md`). A test tool that owns its sockets
//! and never runs in production; a library first, with one executable on top.
//!
//! - [`emit`]: log emitters, writing rotating files the way a plant logger writes them.
//! - [`opc`]: a configurable OPC UA server on a real endpoint, with reactions and a relay.
//! - [`channel`]: a telegram channel held by core's channel file, speaking a catalog, with
//!   cyclic and on-demand messages and a monitor.
//! - [`controller`]: the simulated controller, its behaviour a rules file, riding a channel.
//! - [`modbus`]: a Modbus/TCP server, a device's four tables on a real socket.
//! - [`ethernetip`]: an EtherNet/IP adapter, its assemblies over explicit messages and Class 1 I/O.
//! - [`ethercat`]: an emulated EtherCAT segment, SubDevices answering a master's frames on a raw
//!   network interface (it runs on Linux).
//! - [`fisica`]: a plant's scene, its bodies' motion headless at a fixed step, its sensors.
//! - [`reflexo`]: ready-made models (drive, conveyor, sensor, actuator) binding a device's points to
//!   a scene.
//! - [`profinet`]: a PROFINET device's discovery and naming on a raw network interface (it runs on
//!   Linux, where aranha's raw link is).
//! - [`bench`]: the bench file, every part started behind one handle, every part's status.
//! - [`status`]: the bench's status line for a program, as the executable writes it with
//!   `--ready json`.
//! - [`frames`]: the frames the parts exchange, offered to a program's connection with
//!   `--frames <host:port>`.
//!
//! Nothing here names a device, a vendor or a product: what a controller's telegrams mean is
//! configuration (a channel file, a catalog, a rules file), as in core (`docs/questions.md` Q8).

pub mod bench;
pub mod channel;
pub mod controller;
pub mod emit;
pub mod ethercat;
pub mod ethernetip;
pub mod frames;
pub mod fisica;
pub mod modbus;
pub mod opc;
pub mod profinet;
pub mod reflexo;
pub mod status;
pub mod timer;
