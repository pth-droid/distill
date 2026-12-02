//! Apparatus templates: fixed cutaway drawings with named slots and flow paths.
//!
//! The model only chooses a template, labels its slots and puts flows on its
//! paths. Every drawing, coordinate and colour stays here.

use std::f64::consts::PI;

use serde_json::{json, Map, Value};

pub struct Slot {
    pub id: &'static str,
    pub description: &'static str,
    pub at: (i32, i32),
    pub to: Option<(i32, i32)>,
}

pub struct Path {
    pub id: &'static str,
    pub description: &'static str,
    pub kinds: &'static [&'static str],
    pub d: &'static [&'static str],
}

pub struct Template {
    pub id: &'static str,
    pub description: &'static str,
    pub slots: &'static [Slot],
    pub paths: &'static [Path],
}

fn f1(value: f64) -> String {
    format!("{value:.1}")
}

/// A sine-like path between two points, for radiant heat.
pub fn wave(x1: f64, y1: f64, x2: f64, y2: f64, amplitude: f64, waves: usize) -> String {
    let length = (x2 - x1).hypot(y2 - y1);
    let (ux, uy) = ((x2 - x1) / length, (y2 - y1) / length);
    let (nx, ny) = (-uy, ux);
    let steps = waves * 8;
    let mut points = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        let t = step as f64 / steps as f64;
        let offset = amplitude * (t * waves as f64 * 2.0 * PI).sin();
        points.push(format!(
            "{} {}",
            f1(x1 + ux * length * t + nx * offset),
            f1(y1 + uy * length * t + ny * offset)
        ));
    }
    format!("M {}", points.join(" L "))
}

/// Deterministic bean ellipses with a centre crease.
pub fn beans(
    cx: f64,
    cy: f64,
    columns: usize,
    rows: usize,
    spacing: f64,
    class: &str,
    skew: f64,
) -> String {
    const JITTER: [f64; 5] = [0.0, 3.0, 1.0, 4.0, 2.0];
    let mut out = String::new();
    for row in 0..rows {
        let count = columns - row % 2;
        for column in 0..count {
            let x = cx
                + (column as f64 - columns as f64 / 2.0) * spacing
                + (row % 2) as f64 * spacing / 2.0
                + JITTER[(row + column) % 5]
                - 2.0;
            let y = cy + row as f64 * spacing * 0.72 + skew * column as f64;
            let angle = (row * 37 + column * 53) % 120;
            let angle = angle as i64 - 60;
            out.push_str(&format!(
                r#"<g transform="translate({} {}) rotate({angle})"><ellipse class="{class}" rx="6.5" ry="4.6"/><path class="ap-crease" d="M -4.5 0 Q 0 -1.6 4.5 0"/></g>"#,
                f1(x),
                f1(y)
            ));
        }
    }
    out
}

pub fn particles(x1: f64, x2: f64, y1: f64, y2: f64, count: usize, class: &str) -> String {
    let mut out = String::new();
    for index in 0..count {
        let x = x1 + (x2 - x1) * ((index as f64 * 0.618034) % 1.0);
        let y = y1 + (y2 - y1) * ((index as f64 * 0.381966 + (index % 3) as f64 * 0.11) % 1.0);
        let r = 2.2 + (index % 4) as f64 * 0.7;
        out.push_str(&format!(
            r#"<circle class="{class}" cx="{}" cy="{}" r="{}"/>"#,
            f1(x),
            f1(y),
            f1(r)
        ));
    }
    out
}

fn drum_drawing() -> String {
    let mut vanes = String::new();
    for degrees in [25.0f64, 145.0, 265.0] {
        let a = degrees.to_radians();
        vanes.push_str(&format!(
            r#"<line class="ap-vane" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
            f1(330.0 + 104.0 * a.cos()),
            f1(270.0 + 104.0 * a.sin()),
            f1(330.0 + 80.0 * a.cos()),
            f1(270.0 + 80.0 * a.sin())
        ));
    }
    let mut flames = String::new();
    for x in [262, 296, 330, 364, 398] {
        flames.push_str(&format!(
            r#"<path class="ap-flame" d="M {x} 470 C {} 452, {} 440, {x} 424 C {} 440, {} 452, {x} 470 Z"/>"#,
            x - 14,
            x - 4,
            x + 4,
            x + 14
        ));
    }
    let mut fan = String::new();
    for degrees in [0.0f64, 120.0, 240.0] {
        let a = degrees.to_radians();
        let b = (degrees + 40.0).to_radians();
        fan.push_str(&format!(
            r#"<path class="ap-dark" d="M 640 60 L {} {} L {} {} Z"/>"#,
            f1(640.0 + 18.0 * a.cos()),
            f1(60.0 + 18.0 * a.sin()),
            f1(640.0 + 18.0 * b.cos()),
            f1(60.0 + 18.0 * b.sin())
        ));
    }
    [
        // Hopper with green coffee, and its chute into the drum.
        r#"<path class="ap-metal" d="M 250 40 L 370 40 L 335 110 L 285 110 Z"/>"#.to_string(),
        beans(310.0, 58.0, 6, 3, 14.0, "ap-green", 0.0),
        r#"<rect class="ap-metal" x="297" y="108" width="26" height="46"/>"#.to_string(),
        // Air inlet at the back of the drum.
        r#"<rect class="ap-metal" x="40" y="288" width="176" height="24"/>"#.to_string(),
        // Exhaust duct, damper, chaff cyclone, fan and stack.
        r#"<rect class="ap-metal" x="408" y="110" width="24" height="88"/>"#.to_string(),
        r#"<rect class="ap-metal" x="408" y="110" width="196" height="24"/>"#.to_string(),
        r#"<line class="ap-damper" x1="492" y1="113" x2="508" y2="131"/><circle class="ap-dark" cx="500" cy="122" r="3.5"/>"#.to_string(),
        r#"<path class="ap-metal" d="M 600 92 L 680 92 L 680 172 L 652 250 L 628 250 L 600 172 Z"/>"#.to_string(),
        r#"<rect class="ap-metal" x="620" y="250" width="40" height="30" rx="3"/>"#.to_string(),
        r#"<circle class="ap-metal" cx="640" cy="60" r="24"/>"#.to_string() + &fan,
        r#"<rect class="ap-metal" x="630" y="0" width="20" height="38"/>"#.to_string(),
        // The rotating drum: wall, vanes, tumbling beans and a rotation cue.
        r#"<circle class="ap-drum" cx="330" cy="270" r="118"/>"#.to_string() + &vanes,
        beans(330.0, 318.0, 12, 5, 15.0, "ap-bean", -0.9),
        r#"<path class="ap-rotation" d="M 262 196 A 92 92 0 0 1 398 196"/><path class="ap-rotation-head" d="M 398 196 l -11 -1 l 6 -9 Z"/>"#.to_string(),
        // Radiant heater, such as a halogen lamp, inside the drum front.
        r#"<rect class="ap-lamp" x="395" y="205" width="60" height="16" rx="8"/>"#.to_string(),
        r#"<path class="ap-filament" d="M 401 213 l 6 -4 l 6 8 l 6 -8 l 6 8 l 6 -8 l 6 8 l 6 -8 l 6 4"/>"#.to_string(),
        // Burner under the drum.
        flames,
        r#"<rect class="ap-metal" x="230" y="470" width="200" height="14" rx="3"/>"#.to_string(),
        // Temperature probes: bean mass and drum air.
        r#"<line class="ap-probe" x1="490" y1="392" x2="372" y2="338"/><circle class="ap-dark" cx="372" cy="338" r="4"/>"#.to_string(),
        r#"<line class="ap-probe" x1="490" y1="252" x2="398" y2="252"/><circle class="ap-dark" cx="398" cy="252" r="4"/>"#.to_string(),
        // Drop chute and cooling tray.
        r#"<path class="ap-metal" d="M 430 332 L 446 322 L 566 410 L 548 420 Z"/>"#.to_string(),
        r#"<rect class="ap-metal" x="520" y="410" width="240" height="40" rx="12"/>"#.to_string(),
        beans(640.0, 418.0, 13, 2, 15.0, "ap-bean", 0.0),
    ]
    .concat()
}

fn espresso_drawing() -> String {
    let mut holes = String::new();
    for x in (488..636).step_by(9) {
        holes.push_str(&format!(r#"<circle class="ap-hole" cx="{x}" cy="203" r="1.8"/>"#));
    }
    let mut filter_holes = String::new();
    for x in (494..630).step_by(9) {
        filter_holes.push_str(&format!(
            r#"<circle class="ap-hole" cx="{x}" cy="275" r="1.6"/>"#
        ));
    }
    let coil = format!("M 268 236 {}", vec!["q 7 -12 14 0 q 7 12 14 0"; 5].join(" "));
    [
        // Water reservoir and its water.
        r#"<rect class="ap-glass" x="30" y="150" width="90" height="250" rx="6"/>"#.to_string(),
        r#"<rect class="ap-water" x="33" y="250" width="84" height="147" rx="4"/>"#.to_string(),
        r#"<path class="ap-line" d="M 117 380 L 160 370"/>"#.to_string(),
        // Pump, with its line to the pressure gauge.
        r#"<circle class="ap-metal" cx="190" cy="360" r="30"/><path class="ap-dark" d="M 190 340 L 200 372 L 180 372 Z"/>"#.to_string(),
        r#"<line class="ap-line" x1="190" y1="330" x2="190" y2="154"/>"#.to_string(),
        r#"<circle class="ap-metal" cx="190" cy="120" r="34"/><circle class="ap-inner" cx="190" cy="120" r="26"/>"#.to_string(),
        r#"<path class="ap-tick" d="M 170 134 L 175 130 M 190 98 L 190 104 M 210 134 L 205 130"/>"#.to_string(),
        r#"<line class="ap-needle" x1="190" y1="120" x2="205" y2="104"/><circle class="ap-dark" cx="190" cy="120" r="3.5"/>"#.to_string(),
        // Boiler with its heating element.
        r#"<rect class="ap-metal" x="250" y="120" width="180" height="140" rx="22"/>"#.to_string(),
        r#"<rect class="ap-water" x="258" y="150" width="164" height="102" rx="14"/>"#.to_string(),
        format!(r#"<path class="ap-element" d="{coil}"/>"#),
        r#"<path class="ap-line" d="M 220 350 C 240 330, 250 290, 258 252"/>"#.to_string(),
        r#"<path class="ap-line" d="M 430 150 L 470 150"/>"#.to_string(),
        // Group head, shower screen, headspace, puck, filter, portafilter and spout.
        r#"<rect class="ap-metal" x="470" y="110" width="180" height="88" rx="8"/>"#.to_string(),
        r#"<rect class="ap-metal" x="480" y="198" width="160" height="8"/>"#.to_string() + &holes,
        r#"<path class="ap-metal" d="M 474 206 L 646 206 L 640 286 L 480 286 Z"/>"#.to_string(),
        r#"<rect class="ap-water" x="486" y="208" width="148" height="24"/>"#.to_string(),
        r#"<rect class="ap-coffee" x="486" y="232" width="148" height="40"/>"#.to_string(),
        particles(490.0, 630.0, 236.0, 268.0, 40, "ap-grounds"),
        r#"<rect class="ap-metal" x="484" y="272" width="152" height="6"/>"#.to_string() + &filter_holes,
        r#"<rect class="ap-metal" x="646" y="240" width="140" height="16" rx="7"/>"#.to_string(),
        r#"<path class="ap-metal" d="M 548 286 L 572 286 L 566 312 L 554 312 Z"/>"#.to_string(),
        // Cup with espresso.
        r#"<path class="ap-glass" d="M 505 372 L 615 372 L 606 446 Q 560 458 514 446 Z"/>"#.to_string(),
        r#"<path class="ap-coffee" d="M 509 404 L 611 404 L 606 446 Q 560 458 514 446 Z"/>"#.to_string(),
        r#"<path class="ap-glass" d="M 615 386 C 646 386, 646 426, 610 428"/>"#.to_string(),
    ]
    .concat()
}

fn pour_over_drawing() -> String {
    let x_at = |y: f64, side: &str| {
        if side == "left" {
            300.0 + (y - 186.0) * 76.0 / 136.0
        } else {
            500.0 - (y - 186.0) * 76.0 / 136.0
        }
    };
    let bed = format!(
        "M {} 232 L {} 232 L 424 322 L 376 322 Z",
        f1(x_at(232.0, "left")),
        f1(x_at(232.0, "right"))
    );
    let water = format!(
        "M {} 212 L {} 212 L {} 232 L {} 232 Z",
        f1(x_at(212.0, "left")),
        f1(x_at(212.0, "right")),
        f1(x_at(232.0, "right")),
        f1(x_at(232.0, "left"))
    );
    let mut ribs = String::new();
    for i in [1.0f64, 5.0] {
        ribs.push_str(&format!(
            r#"<line class="ap-line" x1="{}" y1="200" x2="{}" y2="318"/>"#,
            f1(x_at(200.0, "left") + 14.0 * i),
            f1(376.0 + 8.0 * i)
        ));
    }
    let bubbles = [
        (350.0f64, 226.0f64, 4.0f64),
        (372.0, 222.0, 3.0),
        (420.0, 224.0, 4.5),
        (446.0, 227.0, 3.0),
    ]
    .iter()
    .map(|(x, y, r)| {
        let label = if r.fract() == 0.0 {
            format!("{}", *r as i64)
        } else {
            format!("{r}")
        };
        format!(
            r#"<circle class="ap-bubble" cx="{}" cy="{}" r="{label}"/>"#,
            *x as i64, *y as i64
        )
    })
    .collect::<String>();
    [
        // Kettle with handle and gooseneck spout.
        r#"<rect class="ap-metal" x="40" y="70" width="150" height="110" rx="26"/>"#.to_string(),
        r#"<path class="ap-handle" d="M 46 96 C 4 96, 4 164, 46 164"/>"#.to_string(),
        r#"<rect class="ap-metal" x="80" y="56" width="70" height="16" rx="6"/>"#.to_string(),
        r#"<path class="ap-spout" d="M 186 150 C 236 150, 236 92, 332 90"/>"#.to_string(),
        // Dripper cone, filter paper, slurry water, coffee bed and bloom bubbles.
        r#"<path class="ap-metal" d="M 286 176 L 514 176 L 434 334 L 366 334 Z"/>"#.to_string(),
        r#"<path class="ap-paper" d="M 300 186 L 500 186 L 424 322 L 376 322 Z"/>"#.to_string() + &ribs,
        format!(r#"<path class="ap-water" d="{water}"/><path class="ap-coffee" d="{bed}"/>"#),
        particles(345.0, 455.0, 240.0, 314.0, 44, "ap-grounds"),
        bubbles,
        // Carafe with brewed coffee.
        r#"<rect class="ap-metal" x="360" y="334" width="80" height="12" rx="3"/>"#.to_string(),
        r#"<path class="ap-glass" d="M 330 380 L 470 380 L 480 470 Q 400 490 320 470 Z"/>"#.to_string(),
        r#"<path class="ap-coffee" d="M 326 430 L 474 430 L 480 470 Q 400 490 320 470 Z"/>"#.to_string(),
    ]
    .concat()
}

const DRUM_SLOTS: &[Slot] = &[
    Slot { id: "hopper", description: "Hopper holding green coffee before charge", at: (226, 48), to: None },
    Slot { id: "drum", description: "Rotating drum wall", at: (196, 172), to: Some((246, 188)) },
    Slot { id: "bean_mass", description: "Tumbling bean mass inside the drum", at: (238, 372), to: Some((282, 342)) },
    Slot { id: "burner", description: "Gas burner and flame under the drum", at: (204, 462), to: None },
    Slot { id: "radiant_element", description: "Radiant heater such as a halogen lamp, or a hot drum surface", at: (478, 196), to: Some((455, 210)) },
    Slot { id: "air_inlet", description: "Air inlet at the back of the drum", at: (64, 266), to: None },
    Slot { id: "exhaust", description: "Exhaust duct leaving the drum", at: (386, 98), to: None },
    Slot { id: "damper", description: "Damper or airflow control in the exhaust", at: (500, 86), to: None },
    Slot { id: "cyclone", description: "Chaff cyclone separating chaff from exhaust air", at: (708, 140), to: None },
    Slot { id: "fan", description: "Exhaust fan drawing air through the drum", at: (684, 34), to: None },
    Slot { id: "bt_probe", description: "Bean temperature probe in the bean mass", at: (516, 404), to: None },
    Slot { id: "et_probe", description: "Environment (air) temperature probe", at: (516, 252), to: None },
    Slot { id: "cooling_tray", description: "Cooling tray where roasted beans are stirred and air-cooled", at: (776, 398), to: None },
];

const DRUM_PATHS: &[Path] = &[
    Path { id: "flame_to_drum", description: "Burner heat rising to the drum", kinds: &["conduction", "convection", "radiation"], d: &["M 282 424 Q 284 406 292 392", "M 330 422 L 330 394", "M 378 424 Q 376 406 368 392"] },
    Path { id: "drum_to_beans", description: "Heat from the hot drum wall into beans that touch it", kinds: &["conduction"], d: &["M 240 340 L 266 330", "M 330 392 L 330 366", "M 420 340 L 396 330"] },
    Path { id: "hot_air", description: "Hot air drawn from the inlet through the drum and over the beans to the exhaust", kinds: &["convection", "air"], d: &["M 50 300 L 214 300 C 262 300, 272 236, 326 230 S 396 208, 416 192"] },
    Path { id: "radiant_heat", description: "Radiant heat from the heater or hot surfaces onto the beans", kinds: &["radiation"], d: &[] },
    Path { id: "bean_moisture", description: "Water vapour and gases leaving the beans", kinds: &["gas"], d: &["M 300 318 C 300 270, 380 236, 412 200"] },
    Path { id: "exhaust_path", description: "Exhaust air through the duct, damper, cyclone and fan; the fan sets drum pressure", kinds: &["air", "gas", "pressure"], d: &["M 420 196 L 420 122 L 600 122 C 648 122, 664 158, 640 156 L 640 86 L 640 6"] },
    Path { id: "charge", description: "Green coffee charged from the hopper into the drum", kinds: &["material"], d: &["M 310 62 L 310 182"] },
    Path { id: "drop", description: "Roasted beans dropped into the cooling tray", kinds: &["material"], d: &["M 432 340 L 558 424"] },
    Path { id: "cooling_air", description: "Air drawn up through the cooling tray", kinds: &["air"], d: &["M 580 498 L 580 456", "M 640 498 L 640 456", "M 700 498 L 700 456"] },
];

const ESPRESSO_SLOTS: &[Slot] = &[
    Slot { id: "reservoir", description: "Water reservoir", at: (75, 130), to: None },
    Slot { id: "pump", description: "Pump that builds brewing pressure", at: (236, 402), to: None },
    Slot { id: "gauge", description: "Pressure gauge", at: (144, 76), to: None },
    Slot { id: "boiler", description: "Boiler or heat exchanger holding hot water", at: (340, 100), to: None },
    Slot { id: "heating_element", description: "Heating element in the boiler", at: (238, 286), to: Some((272, 240)) },
    Slot { id: "group_head", description: "Group head delivering water to the basket", at: (676, 120), to: None },
    Slot { id: "shower_screen", description: "Shower screen spreading water over the puck", at: (700, 182), to: Some((640, 202)) },
    Slot { id: "headspace", description: "Water above the puck", at: (700, 214), to: Some((634, 220)) },
    Slot { id: "puck", description: "Compacted coffee puck", at: (700, 300), to: Some((634, 256)) },
    Slot { id: "basket_filter", description: "Basket filter holes under the puck", at: (456, 300), to: Some((488, 276)) },
    Slot { id: "portafilter", description: "Portafilter holding the basket", at: (790, 218), to: Some((770, 240)) },
    Slot { id: "cup", description: "Cup collecting the espresso", at: (660, 430), to: None },
];

const ESPRESSO_PATHS: &[Path] = &[
    Path { id: "supply", description: "Water from the reservoir through the pump into the boiler", kinds: &["water"], d: &["M 112 380 L 162 368", "M 214 344 C 236 326, 248 292, 256 254"] },
    Path { id: "boiler_heat", description: "Heat from the element into the boiler water", kinds: &["conduction", "convection"], d: &["M 296 236 L 296 182", "M 340 236 L 340 170", "M 384 236 L 384 182"] },
    Path { id: "to_group", description: "Hot water from the boiler to the group head", kinds: &["water"], d: &["M 430 150 L 520 150 L 560 192"] },
    Path { id: "shower", description: "Water spreading from the shower screen onto the puck", kinds: &["water"], d: &["M 504 206 L 504 230", "M 540 206 L 540 230", "M 580 206 L 580 230", "M 616 206 L 616 230"] },
    Path { id: "pressure_on_puck", description: "Brewing pressure pressing water into the puck", kinds: &["pressure"], d: &["M 462 150 L 462 232", "M 658 150 L 658 232"] },
    Path { id: "percolation", description: "Water flowing down through the coffee bed", kinds: &["water"], d: &["M 500 236 L 500 284", "M 526 236 L 526 284", "M 592 236 L 592 284", "M 618 236 L 618 284"] },
    Path { id: "channel", description: "A channel: a fast path where water bypasses most of the coffee", kinds: &["water"], d: &["M 552 234 L 566 246 L 556 258 L 568 270 L 560 284"] },
    Path { id: "dissolved_solids", description: "Dissolved coffee solids carried out of the puck", kinds: &["material"], d: &["M 600 266 C 598 292, 576 300, 566 314"] },
    Path { id: "to_cup", description: "Espresso flowing from the spout into the cup", kinds: &["water"], d: &["M 560 314 L 560 392"] },
];

const POUR_OVER_SLOTS: &[Slot] = &[
    Slot { id: "kettle", description: "Kettle with a gooseneck spout", at: (40, 46), to: None },
    Slot { id: "water_stream", description: "Poured water stream", at: (306, 150), to: Some((356, 140)) },
    Slot { id: "filter_paper", description: "Paper filter lining the cone", at: (262, 230), to: Some((312, 210)) },
    Slot { id: "slurry", description: "Water standing above the coffee bed", at: (536, 222), to: Some((474, 222)) },
    Slot { id: "coffee_bed", description: "Ground coffee bed", at: (540, 286), to: Some((444, 286)) },
    Slot { id: "bloom", description: "Bloom: gas escaping from fresh grounds", at: (476, 188), to: Some((446, 222)) },
    Slot { id: "cone", description: "Cone dripper wall and ribs", at: (536, 168), to: Some((510, 180)) },
    Slot { id: "drip", description: "Brewed coffee dripping from the cone", at: (452, 360), to: Some((404, 360)) },
    Slot { id: "carafe", description: "Carafe or server", at: (500, 470), to: None },
];

const POUR_OVER_PATHS: &[Path] = &[
    Path { id: "pour", description: "Water poured from the kettle onto the bed", kinds: &["water"], d: &["M 334 92 C 362 118, 394 160, 400 210"] },
    Path { id: "percolation", description: "Water percolating down through the coffee bed", kinds: &["water"], d: &["M 360 238 L 386 312", "M 400 238 L 400 316", "M 440 238 L 414 312"] },
    Path { id: "bypass", description: "Water running down the filter wall past the bed", kinds: &["water"], d: &["M 306 198 L 372 314", "M 494 198 L 428 314"] },
    Path { id: "bloom_gas", description: "Carbon dioxide and other gases rising from the grounds", kinds: &["gas"], d: &["M 360 226 C 354 208, 368 200, 360 182", "M 432 224 C 440 208, 426 198, 434 180"] },
    Path { id: "extraction", description: "Dissolved coffee solids leaving the bed", kinds: &["material"], d: &["M 384 270 C 394 290, 400 306, 400 328"] },
    Path { id: "drip", description: "Brew dripping into the carafe", kinds: &["water"], d: &["M 400 336 L 400 400"] },
];

pub const TEMPLATES: &[Template] = &[
    Template {
        id: "drum_roaster",
        description: "A drum roaster in side cutaway: hopper, rotating drum with tumbling beans, gas burner below, an optional radiant heater such as a halogen lamp, air inlet, exhaust duct with damper, chaff cyclone, fan, bean and air probes, cooling tray.",
        slots: DRUM_SLOTS,
        paths: DRUM_PATHS,
    },
    Template {
        id: "espresso",
        description: "An espresso machine in cutaway: reservoir, pump, pressure gauge, boiler with heating element, group head, shower screen, headspace water, coffee puck, basket filter, portafilter and cup.",
        slots: ESPRESSO_SLOTS,
        paths: ESPRESSO_PATHS,
    },
    Template {
        id: "pour_over",
        description: "A pour-over in cutaway: kettle, water stream, cone dripper with filter paper, slurry water, coffee bed with bloom bubbles, drip and carafe.",
        slots: POUR_OVER_SLOTS,
        paths: POUR_OVER_PATHS,
    },
];

pub fn template(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|template| template.id == id)
}

impl Template {
    pub fn slot(&self, id: &str) -> Option<&'static Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    pub fn path(&self, id: &str) -> Option<&'static Path> {
        self.paths.iter().find(|path| path.id == id)
    }

    pub fn drawing(&self) -> String {
        match self.id {
            "drum_roaster" => drum_drawing(),
            "espresso" => espresso_drawing(),
            _ => pour_over_drawing(),
        }
    }

    pub fn path_data(&self, path: &str) -> Vec<String> {
        if self.id == "drum_roaster" && path == "radiant_heat" {
            return vec![
                wave(412.0, 226.0, 356.0, 302.0, 7.0, 4),
                wave(440.0, 226.0, 410.0, 300.0, 7.0, 3),
            ];
        }
        self.path(path)
            .map(|path| path.d.iter().map(|d| d.to_string()).collect())
            .unwrap_or_default()
    }
}

/// What the model may choose: descriptions, slot IDs and path kinds, without drawing data.
pub fn catalogue() -> Value {
    let mut out = Map::new();
    for template in TEMPLATES {
        let mut slots = Map::new();
        for slot in template.slots {
            slots.insert(slot.id.to_string(), json!(slot.description));
        }
        let mut paths = Map::new();
        for path in template.paths {
            paths.insert(
                path.id.to_string(),
                json!({"description": path.description, "kinds": path.kinds}),
            );
        }
        out.insert(
            template.id.to_string(),
            json!({
                "description": template.description,
                "slots": slots,
                "paths": paths,
            }),
        );
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn digest(text: &str) -> String {
        format!("{:x}", Sha256::digest(text.as_bytes()))
    }

    #[test]
    fn draws_the_same_drawings_as_python() {
        assert_eq!(
            digest(&drum_drawing()),
            "a4ec0ef9a57693b81c94c4b21469bffb39075dfb0aa38eeaf5c9d913841dec2e"
        );
        assert_eq!(
            digest(&espresso_drawing()),
            "b5d4cb4cd5777ffeb0056a68f3940c5cb2bf14e8159b30ad9b5c02418bf054e2"
        );
        assert_eq!(
            digest(&pour_over_drawing()),
            "4d12e85f128628dfda818c739dd527d0fe5111c26eee71c90014e99e6288dbd4"
        );
    }

    #[test]
    fn catalogues_every_template_without_geometry() {
        let text = crate::pyjson::dumps(&catalogue());
        assert_eq!(
            digest(&text),
            "36fc50c1965299472bf79662654066d18df0facb925beca7c810be87af5437dc"
        );
    }
}
