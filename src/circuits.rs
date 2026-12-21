//! ESP32 header maps, pin allocation and the wiring list share the definitions
//! used to emit firmware. Pins are silk-screen labels, never header positions.
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub key: &'static str,
    pub name: &'static str,
    pub fqbn: &'static str,
    bus: [&'static str; 2],
    analog: &'static [&'static str],
    io: &'static [&'static str],
}

// Reserve boot straps, flash, native USB and the console. GPIO34/35 on the
// classic module are inputs only. The Nano sketch uses Dn/An in either mode.
const CLASSIC: Board = Board {
    key: "classic",
    name: "ESP32 DevKitC / WROOM",
    fqbn: "esp32:esp32:esp32",
    bus: ["21", "22"],
    analog: &["34", "35"],
    io: &["25", "26", "27", "32", "33", "18", "19", "23", "13", "14", "4"],
};

pub const BOARDS: &[Board] = &[
    CLASSIC,
    Board { key: "doit", name: "DOIT DevKit V1", fqbn: "esp32:esp32:esp32doit-devkit-v1", ..CLASSIC },
    Board {
        key: "s3",
        name: "ESP32-S3 DevKitC-1",
        fqbn: "esp32:esp32:esp32s3",
        bus: ["8", "9"],
        analog: &["4", "1", "2"],
        io: &["5", "6", "7", "10", "11", "12", "13", "14", "15", "16", "17", "18"],
    },
    Board { key: "c3", name: "ESP32-C3 DevKitM-1", fqbn: "esp32:esp32:esp32c3", bus: ["4", "5"], analog: &["0", "1"], io: &["6", "7", "10", "3"] },
    Board {
        key: "c6",
        name: "ESP32-C6 DevKitC-1",
        fqbn: "esp32:esp32:esp32c6",
        bus: ["6", "7"],
        analog: &["0", "1", "2", "3"],
        io: &["18", "19", "20", "21", "22", "23", "10", "11"],
    },
    // The core's artificial Arduino numbering breaks the C NeoPixel driver.
    // Dn and An still identify the same headers in GPIO numbering mode.
    Board {
        key: "nano",
        name: "Arduino Nano ESP32",
        fqbn: "esp32:esp32:nano_nora:PinNumbers=byGPIONumber",
        bus: ["A4", "A5"],
        analog: &["A0", "A1", "A3"],
        io: &["D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10"],
    },
];

pub fn board(key: &str) -> Option<Board> {
    let key = match key {
        "arduino:esp32:nano_nora" | "esp32:esp32:nano_nora" => "nano",
        other => other,
    };
    BOARDS.iter().copied().find(|b| b.key == key || b.fqbn == key)
}

pub const MODULES: &[&str] = &[
    "LED",
    "Button",
    "Potentiometer",
    "Photoresistor",
    "Piezo",
    "WS2812B",
    "SG90",
    "DRV8833",
    "HC-SR04",
    "DHT11",
    "DHT22",
    "DS18B20",
    "SSD1306",
    "SH1106",
    "BME280",
    "BMP280",
    "AHT20",
    "SHT31",
    "BH1750",
    "MPU6050",
    "VL53L0X",
    "DS3231",
    "I2C scanner",
];

pub fn module(name: &str) -> Option<&'static str> {
    MODULES.iter().copied().find(|t| t.eq_ignore_ascii_case(name))
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub parts: Vec<&'static str>,
    pub interval: Option<u32>,
    pub pixels: u16,
    pub pins: Vec<(String, String)>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self { parts: vec![], interval: None, pixels: 1, pins: vec![] }
    }
}

impl Recipe {
    pub fn has(&self, name: &str) -> bool {
        self.parts.contains(&name)
    }

    fn check(&self) -> Result<(), String> {
        if self.parts.is_empty() || self.parts.iter().any(|n| !MODULES.contains(n)) {
            return Err("Choose a module first. Tell me the part number printed on it.".into());
        }
        if self.interval.is_some_and(|ms| !(20..=60_000).contains(&ms)) || !(1..=300).contains(&self.pixels) {
            return Err("Use a blink interval of 20 to 60000 ms and between 1 and 300 pixels.".into());
        }
        for (a, b, why) in [
            ("SSD1306", "SH1106", "The two displays use the same address in this design."),
            ("BME280", "BMP280", "These pressure boards can share an address. Choose one."),
            ("MPU6050", "DS3231", "Both would use address 0x68. Choose one, or ask the Workshop to wire AD0 high and use 0x69."),
            ("DHT11", "DHT22", "Select the DHT part number on the case."),
            ("SG90", "DRV8833", "Test the servo and DC driver in separate sketches before combining them."),
        ] {
            if self.has(a) && self.has(b) {
                return Err(format!("{a} and {b}. {why}"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct Sketch {
    pub code: String,
    pub pins: Vec<(String, String)>,
    pub wires: Vec<[String; 3]>,
    pub notes: Vec<String>,
    pub libraries: Vec<&'static str>,
}

impl Sketch {
    pub fn instructions(&self, board: Board) -> String {
        let mut s = format!("{}\n{}\n\n", board.name, board.fqbn);
        for [a, b, c] in &self.wires {
            let _ = writeln!(s, "{a}  —  {b}  —  {c}");
        }
        for note in &self.notes {
            let _ = writeln!(s, "\n{note}");
        }
        if !self.libraries.is_empty() {
            let _ = writeln!(s, "\nArduino libraries\n{}", self.libraries.join(", "));
        }
        s
    }
}

struct Builder<'a> {
    spec: &'a Recipe,
    board: Board,
    out: Sketch,
    constants: String,
    includes: String,
    globals: String,
    setup: String,
    tick: String,
    sample: String,
}

fn label(p: &str) -> String {
    if p.starts_with(['D', 'A']) {
        p.to_owned()
    } else {
        format!("GPIO {p}")
    }
}

impl Builder<'_> {
    fn wire(&mut self, a: impl Into<String>, b: &str, c: impl Into<String>) {
        self.out.wires.push([a.into(), b.into(), c.into()]);
    }
    fn note(&mut self, s: &str) {
        self.out.notes.push(s.to_string())
    }
    fn library(&mut self, name: &'static str, header: &str) {
        if !self.out.libraries.contains(&name) {
            self.out.libraries.push(name);
            let _ = writeln!(self.includes, "#include <{header}.h>");
        }
    }

    fn pin(&mut self, name: &str, analog: bool) -> Result<String, String> {
        let pins = if analog { self.board.analog } else { self.board.io };
        let wanted = self.spec.pins.iter().find(|(k, _)| k == name);
        let pin = pins
            .iter()
            .copied()
            .find(|p| {
                !self.out.pins.iter().any(|(_, n)| n == p)
                    && match wanted {
                        Some((_, n)) => n == p,
                        None => !self.spec.pins.iter().any(|(_, n)| n == p),
                    }
            })
            .ok_or_else(|| {
                format!(
                    "No free, suitable pin for {name} on {}. Available choices for this signal are {}. Check for conflicts.",
                    self.board.name,
                    pins.join(", ")
                )
            })?;
        self.out.pins.push((name.to_owned(), pin.to_owned()));
        let _ = writeln!(self.constants, "constexpr uint8_t PIN_{name} = {pin};");
        Ok(label(pin))
    }

    fn io(&mut self) -> Result<(), String> {
        let r = self.spec;
        if r.has("Button") {
            let p = self.pin("BUTTON", false)?;
            self.wire(p, "switch", "GND");
            self.note("Use opposite switch contacts. The internal pull-up reads LOW when pressed.");
            self.setup.push_str("  pinMode(PIN_BUTTON, INPUT_PULLUP);\n");
            self.tick.push_str(
                r#"  static bool pressed = false, previous = false;
  static uint32_t changed = 0;
  bool raw = digitalRead(PIN_BUTTON) == LOW;
  if (raw != previous) { previous = raw; changed = now; }
  bool justPressed = false;
  if (now - changed >= 25 && raw != pressed) {
    pressed = raw;
    justPressed = pressed;
    Serial.println(pressed ? "Pressed" : "Released");
  }
  (void)justPressed;
"#,
            );
            self.sample.push_str("    showLine(pressed ? \"Pressed\" : \"Released\");\n");
        }
        if r.has("LED") {
            let p = self.pin("LED", false)?;
            self.wire(p, "330 ohm", "LED anode (+)");
            self.wire("GND", "direct", "LED cathode (-)");
            self.setup.push_str("  pinMode(PIN_LED, OUTPUT);\n  digitalWrite(PIN_LED, LOW);\n");
            if r.has("Button") && r.interval.is_none() {
                self.tick.push_str("  digitalWrite(PIN_LED, pressed);\n");
                self.note("Hold the button to light the LED.");
            } else {
                let _ = writeln!(self.tick, "  digitalWrite(PIN_LED, (now / {}UL) & 1);", r.interval.unwrap_or(500));
                if r.has("Button") {
                    self.note("The LED keeps blinking. Check the button separately in Serial Monitor.");
                }
            }
        }
        if r.has("Potentiometer") {
            let p = self.pin("POT", true)?;
            self.wire("3V3", "direct", "10k pot outer A");
            self.wire("GND", "direct", "10k pot outer B");
            self.wire(p, "direct", "Pot wiper");
            self.sample.push_str("    showLine(String(\"Pot \") + analogRead(PIN_POT));\n");
        }
        if r.has("Photoresistor") {
            let p = self.pin("LIGHT", true)?;
            self.wire("3V3", "photoresistor", &p);
            self.wire(p, "10k ohm", "GND");
            self.sample.push_str("    showLine(String(\"Light raw \") + analogRead(PIN_LIGHT));\n");
        }
        if r.has("Piezo") {
            let p = self.pin("PIEZO", false)?;
            self.wire(p, "1k ohm", "Passive piezo +");
            self.wire("GND", "direct", "Passive piezo -");
            self.note("Use a passive piezo disc only. Send B in Serial Monitor for one short beep.");
            self.tick.push_str("  if (key == 'B') tone(PIN_PIEZO, 880, 120);\n");
        }
        if r.has("WS2812B") {
            let p = self.pin("PIXEL", false)?;
            self.library("Adafruit NeoPixel", "Adafruit_NeoPixel");
            self.wire(p, "direct", "74AHCT125 1A");
            self.wire("74AHCT125 1Y", "330 ohm", "First pixel DIN");
            self.wire("External 5 V", "direct", "Strip +5 V and IC VCC");
            self.wire("ESP32 GND", "common", "Supply -, strip GND, IC GND and 1OE");
            self.note("Use a 5 V supply rated for the entire strip. Fit a 1000 uF capacitor rated at least 6.3 V across the strip supply, stripe to ground, and 100 nF across IC power. Tie unused buffer inputs to GND and unused OE pins to 5 V.");
            let _ = writeln!(self.globals, "Adafruit_NeoPixel pixels({}, PIN_PIXEL, NEO_GRB + NEO_KHZ800);", r.pixels);
            self.setup.push_str("  pixels.begin();\n  pixels.clear();\n  pixels.show();\n");
            let _ = writeln!(self.tick, "  static uint32_t lastPixel = 0;\n  if (now - lastPixel >= {}UL) {{", r.interval.unwrap_or(500));
            self.tick.push_str("    lastPixel = now;\n    static uint16_t index = 0;\n    pixels.clear();\n    pixels.setPixelColor(index, pixels.Color(16, 8, 0));\n    pixels.show();\n    index = (index + 1) % pixels.numPixels();\n  }\n");
        }
        Ok(())
    }

    fn motion(&mut self) -> Result<(), String> {
        let r = self.spec;
        if r.has("SG90") {
            let p = self.pin("SERVO", false)?;
            self.wire(p, "signal", "SG90 signal");
            self.wire("External 5 V", "direct", "SG90 supply +");
            self.wire("ESP32 GND", "common", "Supply - and SG90 GND");
            self.note("Use a positional servo that accepts 3.3 V signals, with its own 5 V supply rated for stall current. Test unloaded. Send L, C or R for a short move, X to release. Signal releases after 900 ms.");
            self.tick.push_str(
                r#"  static bool active = false;
  static uint32_t start = 0;
"#,
            );
            if r.has("Button") {
                self.note("Press the button for a short centring pulse train.");
                self.tick.push_str("  if (justPressed && key < 0) key = 'C';\n");
            }
            self.tick.push_str(
                r#"  if (!active && (key == 'L' || key == 'C' || key == 'R')) {
    if (ledcAttach(PIN_SERVO, 50, 14)) {
      uint32_t us = key == 'L' ? 1250 : (key == 'R' ? 1750 : 1500);
      ledcWrite(PIN_SERVO, (us * 16384UL) / 20000UL);
      start = now;
      active = true;
    }
  }
  if (active && (key == 'X' || now - start >= 900)) {
    ledcDetach(PIN_SERVO);
    pinMode(PIN_SERVO, OUTPUT);
    digitalWrite(PIN_SERVO, LOW);
    active = false;
  }
"#,
            );
        }
        if r.has("DRV8833") {
            for (id, port) in [("IN1", "DRV8833 AIN1"), ("IN2", "DRV8833 AIN2")] {
                let p = self.pin(id, false)?;
                self.wire(p, "direct", port);
                let _ = writeln!(self.setup, "  pinMode(PIN_{id}, OUTPUT);\n  digitalWrite(PIN_{id}, LOW);");
            }
            self.wire("3V3", "direct", "DRV8833 SLP");
            self.wire("Motor supply +", "direct", "DRV8833 VM");
            self.wire("ESP32 GND", "common", "Supply - and DRV8833 GND");
            self.wire("AOUT1 / AOUT2", "one each", "DC motor leads");
            self.note("Use a DRV8833 breakout with input pull-downs. Match a separate supply to motor and driver ratings including stall current. Test unloaded. Send F or R for one 500 ms pulse, X to stop.");
            self.tick.push_str("  static bool active = false;\n  static uint32_t start = 0;\n");
            if r.has("Button") {
                self.tick.push_str("  if (justPressed && key < 0) key = 'F';\n");
                self.note("One press requests one short forward pulse.");
            }
            self.tick.push_str(
                r#"  if (!active && (key == 'F' || key == 'R')) {
    digitalWrite(PIN_IN1, key == 'F');
    digitalWrite(PIN_IN2, key == 'R');
    start = now;
    active = true;
  }
  if (active && (key == 'X' || now - start >= 500)) {
    digitalWrite(PIN_IN1, LOW);
    digitalWrite(PIN_IN2, LOW);
    active = false;
  }
"#,
            );
        }
        // Never block a stop behind a temperature conversion or a busy I2C bus.
        if r.has("SG90") || r.has("DRV8833") {
            self.tick.push_str("  if (active) { delay(2); return; }\n");
        }
        Ok(())
    }

    fn sensors(&mut self) -> Result<(), String> {
        let r = self.spec;
        if r.has("HC-SR04") {
            let trig = self.pin("TRIG", false)?;
            let echo = self.pin("ECHO", false)?;
            self.wire(trig, "direct", "HC-SR04 TRIG");
            self.wire("HC-SR04 ECHO", "1k ohm", &echo);
            self.wire(echo, "1.8k ohm", "GND");
            self.wire("External 5 V", "direct", "HC-SR04 VCC");
            self.wire("ESP32 GND", "common", "Supply - and HC-SR04 GND");
            self.note(
                "The ECHO pin outputs 5 V. Use both resistors as a divider. Join the ESP32 input to their midpoint. Never connect ECHO directly to a GPIO.",
            );
            self.setup.push_str("  pinMode(PIN_TRIG, OUTPUT);\n  digitalWrite(PIN_TRIG, LOW);\n  pinMode(PIN_ECHO, INPUT);\n");
            self.sample.push_str(
                r#"    digitalWrite(PIN_TRIG, HIGH);
    delayMicroseconds(10);
    digitalWrite(PIN_TRIG, LOW);
    uint32_t us = pulseIn(PIN_ECHO, HIGH, 30000UL);
    showLine(us ? String(us * 0.01715f, 1) + " cm" : String("No echo"));
"#,
            );
        }
        if r.has("DHT11") || r.has("DHT22") {
            let kind = if r.has("DHT11") { "DHT11" } else { "DHT22" };
            self.library("DHT sensor library", "DHT");
            let data = self.pin("DHT", false)?;
            self.wire("3V3", "direct", format!("{kind} VCC"));
            self.wire("GND", "direct", format!("{kind} GND"));
            self.wire(data, "direct", format!("{kind} DATA"));
            self.wire("3V3", "10k pull-up", format!("{kind} DATA"));
            self.note("Use a DHT sensor rated for 3.3 V. Skip the pull-up if the breakout already has one. On a four-pin sensor leave NC open.");
            let _ = writeln!(self.globals, "DHT dht(PIN_DHT, {kind});");
            self.setup.push_str("  dht.begin();\n");
            self.sample.push_str(
                r#"    float t = dht.readTemperature(), h = dht.readHumidity();
    if (isnan(t) || isnan(h)) showLine("DHT read failed");
    else showLine(String(t, 1) + " C  " + String(h, 1) + " %");
"#,
            );
        }
        if r.has("DS18B20") {
            self.library("Esp32RmtOneWire", "Esp32RmtOneWireBus");
            self.library("Esp32RmtDs18b20", "Esp32RmtDs18b20Sensor");
            let p = self.pin("ONEWIRE", false)?;
            self.wire("3V3", "direct", "DS18B20 VDD");
            self.wire("GND", "direct", "DS18B20 GND");
            self.wire(p, "direct", "DS18B20 DQ");
            self.wire("3V3", "4.7k pull-up", "DS18B20 DQ");
            self.globals.push_str("Esp32RmtOneWireBus ow(digitalPinToGPIONumber(PIN_ONEWIRE));\nEsp32RmtDs18b20Sensor probe;\n");
            self.setup.push_str("  if (ow.Scan() != 1) missing(\"one DS18B20\");\n  probe = Esp32RmtDs18b20Sensor(ow, ow.GetAddress(0));\n  if (probe.GetFamilyCode() != 0x28 || !Esp32RmtDs18b20Sensor::RequestTemperatures(ow, false)) missing(\"DS18B20\");\n");
            self.sample.push_str(
                r#"    float probeC = probe.ReadTemperatureC();
    showLine(isnan(probeC) ? String("Probe missing") : String(probeC, 2) + " C");
    if (!Esp32RmtDs18b20Sensor::RequestTemperatures(ow, false)) missing("DS18B20");
"#,
            );
        }
        Ok(())
    }

    fn bus(&mut self) {
        let r = self.spec;
        let mut devices = vec![];
        for &name in &r.parts {
            match name {
                "SSD1306" | "SH1106" => {
                    self.library("Adafruit GFX Library", "Adafruit_GFX");
                    if name == "SSD1306" {
                        self.library("Adafruit SSD1306", "Adafruit_SSD1306");
                        self.globals.push_str("Adafruit_SSD1306 screen(128, 64, &Wire, -1);\n");
                        self.setup.push_str("  if (!screen.begin(SSD1306_SWITCHCAPVCC, screenAddr, false, false)) missing(\"SSD1306\");\n");
                    } else {
                        self.library("Adafruit SH110X", "Adafruit_SH110X");
                        self.globals.push_str("Adafruit_SH1106G screen(128, 64, &Wire, -1);\n");
                        self.setup.push_str("  if (!screen.begin(screenAddr, false)) missing(\"SH1106\");\n");
                    }
                    self.note("Use a 128 × 64 I2C OLED at 0x3C or 0x3D. The serial monitor shows every line, even when the display fills up.");
                    self.setup.push_str(
                        "  screen.setTextSize(1);\n  screen.setTextColor(1);\n  screen.setTextWrap(false);\n  screen.clearDisplay();\n  screen.display();\n",
                    );
                }
                "BME280" | "BMP280" => {
                    if name == "BME280" {
                        self.library("Adafruit BME280 Library", "Adafruit_BME280");
                        self.globals.push_str("Adafruit_BME280 env;\n");
                        self.sample.push_str("    showLine(String(env.readHumidity(), 1) + \" % RH\");\n");
                    } else {
                        self.library("Adafruit BMP280 Library", "Adafruit_BMP280");
                        self.globals.push_str("Adafruit_BMP280 env;\n");
                    }
                    let _ = writeln!(self.setup, "  if (!env.begin(0x76) && !env.begin(0x77)) missing(\"{name}\");");
                    self.sample
                        .push_str("    showLine(String(env.readTemperature(), 1) + \" C\");\n    showLine(String(env.readPressure()/100.0f, 1) + \" hPa\");\n");
                }
                "AHT20" => {
                    self.library("Adafruit AHTX0", "Adafruit_AHTX0");
                    self.globals.push_str("Adafruit_AHTX0 aht;\n");
                    self.setup.push_str("  if (!aht.begin()) missing(\"AHT20\");\n");
                    self.sample.push_str(
                        r#"    sensors_event_t ah, at;
    if (aht.getEvent(&ah, &at)) showLine(String(at.temperature, 1) + " C  " + String(ah.relative_humidity, 1) + " %");
    else showLine("AHT read failed");
"#,
                    );
                }
                "SHT31" => {
                    self.library("Adafruit SHT31 Library", "Adafruit_SHT31");
                    self.globals.push_str("Adafruit_SHT31 sht;\n");
                    self.setup.push_str("  if (!sht.begin(0x44) && !sht.begin(0x45)) missing(\"SHT31\");\n");
                    self.sample.push_str("    showLine(String(sht.readTemperature(), 1) + \" C  \" + String(sht.readHumidity(), 1) + \" %\");\n");
                }
                "BH1750" => {
                    self.library("BH1750", "BH1750");
                    self.globals.push_str("BH1750 lux;\n");
                    self.setup.push_str("  if (!lux.begin(BH1750::CONTINUOUS_HIGH_RES_MODE, 0x23, &Wire)) missing(\"BH1750 at 0x23\");\n");
                    self.sample.push_str("    showLine(String(lux.readLightLevel(), 1) + \" lux\");\n");
                }
                "MPU6050" => {
                    self.library("Adafruit MPU6050", "Adafruit_MPU6050");
                    self.globals.push_str("Adafruit_MPU6050 imu;\n");
                    self.setup.push_str("  if (!imu.begin()) missing(\"MPU6050\");\n");
                    self.sample.push_str(
                        r#"    sensors_event_t acc, gyro, temp;
    if (imu.getEvent(&acc, &gyro, &temp)) {
      showLine("Accel XYZ (m/s2)");
      showLine(String(acc.acceleration.x,1) + " " + String(acc.acceleration.y,1) + " " + String(acc.acceleration.z,1));
      showLine("Gyro XYZ (rad/s)");
      showLine(String(gyro.gyro.x,1) + " " + String(gyro.gyro.y,1) + " " + String(gyro.gyro.z,1));
    }
"#,
                    );
                }
                "VL53L0X" => {
                    self.library("Adafruit_VL53L0X", "Adafruit_VL53L0X");
                    self.globals.push_str("Adafruit_VL53L0X tof;\n");
                    self.setup.push_str("  if (!tof.begin()) missing(\"VL53L0X\");\n");
                    self.sample.push_str(
                        r#"    VL53L0X_RangingMeasurementData_t range;
    tof.rangingTest(&range, false);
    showLine(range.RangeStatus == 0 ? String(range.RangeMilliMeter) + " mm" : String("Range unavailable"));
"#,
                    );
                }
                "DS3231" => {
                    self.library("RTClib", "RTClib");
                    self.globals.push_str("RTC_DS3231 rtc;\n");
                    self.setup.push_str("  if (!rtc.begin()) missing(\"DS3231\");\n");
                    self.sample.push_str("    showLine(rtc.lostPower() ? String(\"RTC needs setting\") : rtc.now().timestamp());\n");
                }
                "I2C scanner" => {
                    self.sample.push_str(
                        r#"    int found = 0;
    for (uint8_t addr = 8; addr <= 0x77; ++addr) {
      Wire.beginTransmission(addr);
      if (Wire.endTransmission() == 0) {
        showLine(String("I2C 0x") + String(addr, HEX));
        ++found;
      }
    }
    if (!found) showLine("No I2C replies");
"#,
                    );
                    if r.parts.len() > 1 {
                        continue;
                    }
                }
                _ => continue,
            }
            devices.push(name);
        }
        if devices.is_empty() && !r.has("I2C scanner") {
            return;
        }
        if devices.is_empty() || devices == ["I2C scanner"] {
            devices = vec!["I2C breakout"];
        }
        let [sda, scl] = self.board.bus;
        self.includes.insert_str(0, "#include <Wire.h>\n");
        let mut begin = format!("  if (!Wire.begin({sda}, {scl})) missing(\"I2C bus\");\n");
        if r.has("SSD1306") || r.has("SH1106") {
            begin.push_str("  uint8_t screenAddr = 0x3C;\n  Wire.beginTransmission(screenAddr);\n  if (Wire.endTransmission() != 0) {\n    screenAddr = 0x3D;\n    Wire.beginTransmission(screenAddr);\n    if (Wire.endTransmission() != 0) missing(\"OLED\");\n  }\n");
        }
        self.setup.insert_str(0, &begin);
        for m in devices {
            self.wire("3V3", "direct", format!("{m} VIN / VCC"));
            self.wire("GND", "direct", format!("{m} GND"));
            self.wire(label(sda), "I2C", format!("{m} SDA"));
            self.wire(label(scl), "I2C", format!("{m} SCL"));
        }
        self.note("Use I2C breakouts rated for 3.3 V power and logic, with pull-ups to 3.3 V only. Share SDA and SCL in parallel. Verify each address with the I2C scanner if a device is missing.");
    }
}

pub fn generate(board: Board, recipe: &Recipe) -> Result<Sketch, String> {
    recipe.check()?;
    let mut b = Builder {
        spec: recipe,
        board,
        out: Sketch::default(),
        constants: String::new(),
        includes: String::new(),
        globals: String::new(),
        setup: String::new(),
        tick: String::new(),
        sample: String::new(),
    };
    b.note("Disconnect all power before wiring. Match header labels, not positions. Keep 5 V away from ESP32 GPIO. Connect grounds together. Check the module's supply and pinout before applying power.");
    b.note("Open Serial Monitor at 115200 baud. Upload with motor power disconnected.");
    b.io()?;
    b.sensors()?;
    b.bus();
    b.motion()?;
    let screen = recipe.has("SSD1306") || recipe.has("SH1106");
    let mut helpers = String::new();
    if b.setup.contains("missing(") {
        helpers.push_str("void missing(const char *device) {\n  for (;;) {\n    Serial.print(\"Check wiring and address for \");\n    Serial.println(device);\n    delay(2000);\n  }\n}\n\n");
    }
    if b.sample.is_empty() {
        b.sample.push_str("    showLine(String(\"Uptime \") + (now / 1000UL) + \" s\");\n");
    }
    helpers.push_str("void showLine(const String &line) {\n  Serial.println(line);\n");
    if screen {
        helpers.push_str("  screen.println(line);\n");
        b.sample.insert_str(0, "    screen.clearDisplay();\n    screen.setCursor(0, 0);\n");
        b.sample.push_str("    screen.display();\n");
    }
    helpers.push_str("}\n");
    let period = if recipe.has("DHT11") || recipe.has("DHT22") {
        2300
    } else if recipe.has("DS18B20") || recipe.has("I2C scanner") {
        1000
    } else {
        400
    };
    if recipe.has("SG90") || recipe.has("DRV8833") || recipe.has("Piezo") {
        b.tick.insert_str(0, "  int key = Serial.available() ? Serial.read() : -1;\n");
    }
    b.out.code=format!("// {}  |  {}\n// Board: {}\n#include <Arduino.h>\n{}\n{}{}\n{}\nvoid setup() {{\n  Serial.begin(115200);\n{}}}\n\nvoid loop() {{\n  uint32_t now = millis();\n{}  static uint32_t last = now;\n  if (now - last >= {}UL) {{\n    last = now;\n{}  }}\n  delay(5);\n}}\n",
        board.name,recipe.parts.join(" + "),board.fqbn,b.includes,b.constants,b.globals,helpers,b.setup,b.tick,period,b.sample);
    Ok(b.out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parts(parts: &[&'static str]) -> Recipe {
        Recipe { parts: parts.to_vec(), ..Recipe::default() }
    }

    #[test]
    fn every_supported_header_and_part_has_code_and_labelled_connections() {
        for b in BOARDS {
            let pins = b.bus.iter().chain(b.analog).chain(b.io).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(pins.len(), 2 + b.analog.len() + b.io.len(), "{}", b.name);
            for &m in MODULES {
                let sketch = generate(*b, &parts(&[m])).unwrap();
                assert!(sketch.code.contains("void setup()") && sketch.code.contains("void loop()"));
                assert!(!sketch.wires.is_empty() && sketch.wires.iter().all(|r| r.iter().all(|s| !s.is_empty())));
                assert!(sketch.instructions(*b).contains("Disconnect all power"));
            }
            let pair = generate(*b, &parts(&["BME280", "SSD1306"])).unwrap();
            assert_eq!(pair.wires.iter().filter(|w| w[0] == label(b.bus[0]) && w[2].ends_with("SDA")).count(), 2);
            assert_eq!(pair.code.matches("Wire.begin(").count(), 1);
            let echo = generate(*b, &parts(&["HC-SR04"])).unwrap();
            let pin = &echo.wires.iter().find(|r| r[0].ends_with("ECHO") && r[1] == "1k ohm").unwrap()[2];
            assert!(echo.wires.iter().any(|r| &r[0] == pin && r[1] == "1.8k ohm" && r[2] == "GND"));
        }
    }

    #[test]
    fn circuit_checks_conflicts_before_writing_and_motion_waits_for_a_command() {
        for set in [["MPU6050", "DS3231"], ["SSD1306", "SH1106"], ["BMP280", "BME280"], ["DHT22", "DHT11"]] {
            assert!(generate(CLASSIC, &parts(&set)).is_err());
        }
        assert!(generate(board("c3").unwrap(), &parts(&["LED", "Button", "HC-SR04", "DHT22"])).is_err());
        let motor = generate(CLASSIC, &parts(&["Button", "DRV8833", "DS18B20"])).unwrap();
        assert!(motor.code.contains("digitalWrite(PIN_IN1, LOW)") && motor.code.contains("now - start >= 500"));
        assert!(motor.code.find("if (active) { delay(2)").unwrap() < motor.code.find("probe.ReadTemperatureC").unwrap());
        assert!(motor.wires.iter().any(|r| r[0] == "Motor supply +"));
        let servo = generate(CLASSIC, &parts(&["SG90"])).unwrap();
        assert!(servo.code.find("key == 'L'").unwrap() < servo.code.find("ledcAttach").unwrap());
        assert!(servo.code.contains("ledcDetach(PIN_SERVO)"));
    }
}
