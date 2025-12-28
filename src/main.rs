#![feature(never_type)]

use std::{
    fmt::Write as _,
    io::Write as _,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream},
    path::PathBuf,
    time::Duration,
};

use clap::Parser;
use image::{GenericImageView, ImageReader};

static mut TILESZ: u32 = 0;
static mut X_OFFSET: u32 = 0;
static mut Y_OFFSET: u32 = 0;
static mut SERVER_ADDR: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1337));

const CONNECT_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Parser, Debug)]
struct Args {
    #[clap(long)]
    image: PathBuf,

    #[clap(long)]
    x_off: Option<u32>,

    #[clap(long)]
    y_off: Option<u32>,

    #[clap(long)]
    tile_size: Option<u32>,

    #[clap(long)]
    server: Option<SocketAddr>,
}

fn main() -> color_eyre::Result<!> {
    let args = Args::parse();

    // SAFETY: nothing has started yet 🤷
    if let Some(x_off) = args.x_off {
        unsafe { X_OFFSET = x_off };
    }

    if let Some(y_off) = args.y_off {
        unsafe { Y_OFFSET = y_off };
    }

    if let Some(addr) = args.server {
        unsafe { SERVER_ADDR = addr }
    }

    let img = ImageReader::open(args.image)?.decode()?;

    unsafe {
        //
        TILESZ = args.tile_size.unwrap_or(img.width().div_ceil(3));
    }

    let mut handles = vec![];
    for x in (0..img.width()).step_by(unsafe { TILESZ } as usize) {
        for y in (0..img.height()).step_by(unsafe { TILESZ } as usize) {
            let commands = get_tile_string(&img, x, y);
            let handle = std::thread::spawn(move || {
                spam(commands);
            });
            handles.push(handle);
        }
    }

    loop {
        std::thread::yield_now();
    }
}

fn get_tile_string(img: &image::DynamicImage, x: u32, y: u32) -> String {
    // safety: meh its fine
    let tilesz = unsafe { TILESZ };
    let mut s = String::with_capacity((tilesz * tilesz) as usize * "PX 9999 9999 AABBCCDD\n".len());

    let view_width = (x + tilesz).min(img.width() - 1);
    let view_height = (y + tilesz).min(img.height() - 1);

    for xx in x..view_width {
        for yy in y..view_height {
            let [r, g, b, _a] = img.get_pixel(xx, yy).0;

            // offset the image space coordinates into screen space
            let x_offset = (unsafe { X_OFFSET } + xx) % 1920;
            let y_offset = (unsafe { Y_OFFSET } + yy) % 1080;

            // safety: lmao this is so unnecessary
            unsafe {
                write!(s, "PX {x_offset} {y_offset} {r:02x}{g:02x}{b:02x}\n").unwrap_unchecked()
            };
        }
    }

    s
}

fn set_sched_max_rr() -> libc::c_int {
    unsafe {
        libc::sched_setscheduler(
            // set the scheduler for this task
            libc::gettid(),
            // use the round-robin scheduler
            libc::SCHED_RR,
            // set max priority
            &libc::sched_param { sched_priority: 20 },
        )
    }
}

fn spam(commands: String) {
    // safety: kekw
    let server_addr = &unsafe { SERVER_ADDR };
    dbg!(server_addr);

    // set the scheduler to a max prio RR thread so the threads write in turn
    if set_sched_max_rr() != 0 {
        eprintln!(
            "Warning: failed to set scheduler: {}",
            std::io::Error::last_os_error()
        );
    }

    let mut conn = None;
    loop {
        let Some(io) = &mut conn else {
            conn = TcpStream::connect_timeout(&server_addr, CONNECT_TIMEOUT).ok();
            continue;
        };

        let x_offset = unsafe { X_OFFSET };
        let y_offset = unsafe { Y_OFFSET };
        let _ = write!(io, "OFFSET {x_offset} {y_offset}\n");
        let res = io.write_all(commands.as_bytes());
        if let Err(e) = res {
            eprintln!("Failed to send data: {e:?}");
            conn = None;
        }

        std::thread::yield_now();
    }
}
