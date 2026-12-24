//! Dynamic values (`{{fake.…}}` and the Postman `$` spellings), made fresh per occurrence.

use jiff::Timestamp;

/// Names offered for completion and in the reference dialog.
pub const FAKE_NAMES: [&str; 57] = [
    "fake.string.uuid",
    "fake.date.timestamp",
    "fake.date.iso",
    "fake.number.int",
    "fake.datatype.boolean",
    "fake.string.alphanumeric",
    "fake.color.human",
    "fake.color.rgbHex",
    "fake.person.firstName",
    "fake.person.lastName",
    "fake.person.fullName",
    "fake.person.prefix",
    "fake.person.suffix",
    "fake.person.jobTitle",
    "fake.phone.number",
    "fake.internet.email",
    "fake.internet.exampleEmail",
    "fake.internet.username",
    "fake.internet.password",
    "fake.internet.url",
    "fake.internet.domainName",
    "fake.internet.domainSuffix",
    "fake.internet.protocol",
    "fake.internet.ipv4",
    "fake.internet.ipv6",
    "fake.internet.mac",
    "fake.internet.userAgent",
    "fake.system.semver",
    "fake.location.city",
    "fake.location.country",
    "fake.location.countryCode",
    "fake.location.streetAddress",
    "fake.location.latitude",
    "fake.location.longitude",
    "fake.date.past",
    "fake.date.future",
    "fake.date.recent",
    "fake.date.month",
    "fake.date.weekday",
    "fake.company.name",
    "fake.company.catchPhrase",
    "fake.commerce.productName",
    "fake.commerce.department",
    "fake.commerce.price",
    "fake.finance.currencyCode",
    "fake.finance.accountNumber",
    "fake.finance.bitcoinAddress",
    "fake.word.sample",
    "fake.word.words",
    "fake.lorem.word",
    "fake.lorem.words",
    "fake.lorem.sentence",
    "fake.lorem.paragraph",
    "fake.lorem.slug",
    "fake.system.fileName",
    "fake.system.fileExt",
    "fake.system.mimeType",
];

/// Postman spellings, still resolved where stored but never offered.
const ALIASES: [(&str, &str); 58] = [
    ("$guid", "fake.string.uuid"),
    ("$randomUUID", "fake.string.uuid"),
    ("$timestamp", "fake.date.timestamp"),
    ("$isoTimestamp", "fake.date.iso"),
    ("$randomInt", "fake.number.int"),
    ("$randomBoolean", "fake.datatype.boolean"),
    ("$randomAlphaNumeric", "fake.string.alphanumeric"),
    ("$randomColor", "fake.color.human"),
    ("$randomHexColor", "fake.color.rgbHex"),
    ("$randomFirstName", "fake.person.firstName"),
    ("$randomLastName", "fake.person.lastName"),
    ("$randomFullName", "fake.person.fullName"),
    ("$randomNamePrefix", "fake.person.prefix"),
    ("$randomNameSuffix", "fake.person.suffix"),
    ("$randomJobTitle", "fake.person.jobTitle"),
    ("$randomPhoneNumber", "fake.phone.number"),
    ("$randomEmail", "fake.internet.email"),
    ("$randomExampleEmail", "fake.internet.exampleEmail"),
    ("$randomUserName", "fake.internet.username"),
    ("$randomPassword", "fake.internet.password"),
    ("$randomUrl", "fake.internet.url"),
    ("$randomDomainName", "fake.internet.domainName"),
    ("$randomDomainSuffix", "fake.internet.domainSuffix"),
    ("$randomProtocol", "fake.internet.protocol"),
    ("$randomIP", "fake.internet.ipv4"),
    ("$randomIPV6", "fake.internet.ipv6"),
    ("$randomMACAddress", "fake.internet.mac"),
    ("$randomUserAgent", "fake.internet.userAgent"),
    ("$randomSemver", "fake.system.semver"),
    ("$randomCity", "fake.location.city"),
    ("$randomCountry", "fake.location.country"),
    ("$randomCountryCode", "fake.location.countryCode"),
    ("$randomStreetAddress", "fake.location.streetAddress"),
    ("$randomLatitude", "fake.location.latitude"),
    ("$randomLongitude", "fake.location.longitude"),
    ("$randomDatePast", "fake.date.past"),
    ("$randomDateFuture", "fake.date.future"),
    ("$randomDateRecent", "fake.date.recent"),
    ("$randomMonth", "fake.date.month"),
    ("$randomWeekday", "fake.date.weekday"),
    ("$randomCompanyName", "fake.company.name"),
    ("$randomCatchPhrase", "fake.company.catchPhrase"),
    ("$randomProductName", "fake.commerce.productName"),
    ("$randomDepartment", "fake.commerce.department"),
    ("$randomPrice", "fake.commerce.price"),
    ("$randomCurrencyCode", "fake.finance.currencyCode"),
    ("$randomBankAccount", "fake.finance.accountNumber"),
    ("$randomBitcoin", "fake.finance.bitcoinAddress"),
    ("$randomWord", "fake.word.sample"),
    ("$randomWords", "fake.word.words"),
    ("$randomLoremWord", "fake.lorem.word"),
    ("$randomLoremWords", "fake.lorem.words"),
    ("$randomLoremSentence", "fake.lorem.sentence"),
    ("$randomLoremParagraph", "fake.lorem.paragraph"),
    ("$randomLoremSlug", "fake.lorem.slug"),
    ("$randomFileName", "fake.system.fileName"),
    ("$randomFileExt", "fake.system.fileExt"),
    ("$randomMimeType", "fake.system.mimeType"),
];

const FIRST: &str = "Ada Alan Grace Linus Barbara Edsger Margaret Ken Radia Dennis Frances Donald";
const LAST: &str =
    "Hopper Turing Lovelace Torvalds Liskov Dijkstra Hamilton Thompson Perlman Allen";
const PREFIX: &str = "Mr. Mrs. Ms. Dr. Miss";
const SUFFIX: &str = "Jr. Sr. II III PhD MD";
const JOBS: &str = "Engineer Designer Analyst Manager Consultant Architect Director Coordinator";
const COLOURS: &str = "red orange yellow green blue indigo violet teal maroon olive silver";
const CITIES: &str = "Lisbon Osaka Denver Tallinn Nairobi Quito Bergen Adelaide Porto Ghent";
const COUNTRIES: &str = "Portugal Japan Canada Estonia Kenya Ecuador Norway Australia Belgium";
const CODES: &str = "PT JP CA EE KE EC NO AU BE DE FR BR";
const STREETS: &str = "Oak Maple Cedar Elm Birch Willow Pine Ash";
const MONTHS: &str =
    "January February March April May June July August September October November December";
const DAYS: &str = "Monday Tuesday Wednesday Thursday Friday Saturday Sunday";
const DOMAINS: &str = "example kira test sample demo";
const TLDS: &str = "com net org io dev";
const DEPARTMENTS: &str = "Books Games Garden Tools Toys Grocery Music Sports";
const PRODUCTS: &str = "Chair Table Lamp Keyboard Bottle Backpack Clock Notebook";
const ADJECTIVES: &str = "Practical Elegant Rustic Sleek Ergonomic Modular Compact";
const CURRENCIES: &str = "EUR USD GBP JPY CHF SEK NOK AUD CAD BRL";
const WORDS: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor";
const EXTENSIONS: &str = "txt json csv pdf png xml zip md";
const MIME: &str =
    "application/json text/plain text/csv application/pdf image/png application/zip text/html";

/// Random numbers drawn from fresh UUIDs.
struct Dice {
    bytes: Vec<u8>,
}

impl Dice {
    fn byte(&mut self) -> u8 {
        if self.bytes.is_empty() {
            let uuid = kira_core::ids::new_uuid().replace('-', "");
            // The first 12 digits of a v4 UUID carry no fixed bits.
            self.bytes = (0..6)
                .filter_map(|at| u8::from_str_radix(&uuid[at * 2..at * 2 + 2], 16).ok())
                .collect();
        }
        self.bytes.pop().unwrap_or_default()
    }

    fn below(&mut self, bound: u32) -> u32 {
        let value = (0..4).fold(0u32, |n, _| (n << 8) | u32::from(self.byte()));
        value % bound.max(1)
    }

    fn pick(&mut self, words: &'static str) -> &'static str {
        let count = u32::try_from(words.split_whitespace().count()).unwrap_or(1);
        let at = self.below(count) as usize;
        words.split_whitespace().nth(at).unwrap_or_default()
    }

    fn chars(&mut self, alphabet: &str, len: usize) -> String {
        let all: Vec<char> = alphabet.chars().collect();
        let count = u32::try_from(all.len()).unwrap_or(1);
        (0..len).map(|_| all[self.below(count) as usize]).collect()
    }

    fn words(&mut self, count: usize) -> String {
        (0..count)
            .map(|_| self.pick(WORDS))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const ALNUM: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const DIGITS: &str = "0123456789";

fn iso(seconds: i64) -> String {
    Timestamp::from_second(seconds).map_or_else(
        |_| String::new(),
        |t| t.strftime("%Y-%m-%dT%H:%M:%S.000Z").to_string(),
    )
}

/// A value for a catalogued name; `None` otherwise.
pub fn generate(name: &str) -> Option<String> {
    let name = ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, fake)| fake);
    let mut dice = Dice { bytes: Vec::new() };
    let now = Timestamp::now().as_second();
    let day = 86_400;
    let year = 365 * day;
    Some(match name {
        "fake.string.uuid" => kira_core::ids::new_uuid(),
        "fake.date.timestamp" => now.to_string(),
        "fake.date.iso" => iso(now),
        "fake.number.int" => dice.below(1001).to_string(),
        "fake.datatype.boolean" => (dice.below(2) == 1).to_string(),
        "fake.string.alphanumeric" => dice.chars(ALNUM, 1),
        "fake.color.human" => dice.pick(COLOURS).to_owned(),
        "fake.color.rgbHex" => format!("#{}", dice.chars("0123456789abcdef", 6)),
        "fake.person.firstName" => dice.pick(FIRST).to_owned(),
        "fake.person.lastName" => dice.pick(LAST).to_owned(),
        "fake.person.fullName" => format!("{} {}", dice.pick(FIRST), dice.pick(LAST)),
        "fake.person.prefix" => dice.pick(PREFIX).to_owned(),
        "fake.person.suffix" => dice.pick(SUFFIX).to_owned(),
        "fake.person.jobTitle" => format!("{} {}", dice.pick(ADJECTIVES), dice.pick(JOBS)),
        "fake.phone.number" => format!(
            "{}-{}-{}",
            dice.chars(DIGITS, 3),
            dice.chars(DIGITS, 3),
            dice.chars(DIGITS, 4)
        ),
        "fake.internet.email" => email(&mut dice, None),
        "fake.internet.exampleEmail" => email(&mut dice, Some("example.com")),
        "fake.internet.username" => username(&mut dice),
        "fake.internet.password" => dice.chars(ALNUM, 15),
        "fake.internet.url" => format!("https://{}", domain(&mut dice)),
        "fake.internet.domainName" => domain(&mut dice),
        "fake.internet.domainSuffix" => dice.pick(TLDS).to_owned(),
        "fake.internet.protocol" => dice.pick("http https").to_owned(),
        "fake.internet.ipv4" => (0..4)
            .map(|_| dice.below(256).to_string())
            .collect::<Vec<_>>()
            .join("."),
        "fake.internet.ipv6" => (0..8)
            .map(|_| dice.chars("0123456789abcdef", 4))
            .collect::<Vec<_>>()
            .join(":"),
        "fake.internet.mac" => (0..6)
            .map(|_| dice.chars("0123456789abcdef", 2))
            .collect::<Vec<_>>()
            .join(":"),
        "fake.internet.userAgent" => format!(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/{}.0.0.0 Safari/537.36",
            100 + dice.below(40)
        ),
        "fake.system.semver" => format!("{}.{}.{}", dice.below(10), dice.below(20), dice.below(20)),
        "fake.location.city" => dice.pick(CITIES).to_owned(),
        "fake.location.country" => dice.pick(COUNTRIES).to_owned(),
        "fake.location.countryCode" => dice.pick(CODES).to_owned(),
        "fake.location.streetAddress" => {
            format!("{} {} Street", 1 + dice.below(9999), dice.pick(STREETS))
        }
        "fake.location.latitude" => degrees(&mut dice, 90),
        "fake.location.longitude" => degrees(&mut dice, 180),
        "fake.date.past" => iso(now - 1 - i64::from(dice.below(u32::try_from(year).ok()?))),
        "fake.date.future" => iso(now + 1 + i64::from(dice.below(u32::try_from(year).ok()?))),
        "fake.date.recent" => iso(now - 1 - i64::from(dice.below(u32::try_from(day).ok()?))),
        "fake.date.month" => dice.pick(MONTHS).to_owned(),
        "fake.date.weekday" => dice.pick(DAYS).to_owned(),
        "fake.company.name" => format!("{} and {}", dice.pick(LAST), dice.pick(LAST)),
        "fake.company.catchPhrase" => {
            format!(
                "{} {} {}",
                dice.pick(ADJECTIVES),
                dice.pick(WORDS),
                dice.pick(PRODUCTS)
            )
        }
        "fake.commerce.productName" => {
            format!("{} {}", dice.pick(ADJECTIVES), dice.pick(PRODUCTS))
        }
        "fake.commerce.department" => dice.pick(DEPARTMENTS).to_owned(),
        "fake.commerce.price" => format!("{}.{:02}", 1 + dice.below(999), dice.below(100)),
        "fake.finance.currencyCode" => dice.pick(CURRENCIES).to_owned(),
        "fake.finance.accountNumber" => dice.chars(DIGITS, 8),
        "fake.finance.bitcoinAddress" => format!("1{}", dice.chars(ALNUM, 32)),
        "fake.word.sample" | "fake.lorem.word" => dice.pick(WORDS).to_owned(),
        "fake.word.words" | "fake.lorem.words" => dice.words(3),
        "fake.lorem.sentence" => sentence(&mut dice),
        "fake.lorem.paragraph" => (0..3)
            .map(|_| sentence(&mut dice))
            .collect::<Vec<_>>()
            .join(" "),
        "fake.lorem.slug" => dice.words(3).replace(' ', "-"),
        "fake.system.fileName" => format!("{}.{}", dice.chars(LOWER, 8), dice.pick(EXTENSIONS)),
        "fake.system.fileExt" => dice.pick(EXTENSIONS).to_owned(),
        "fake.system.mimeType" => dice.pick(MIME).to_owned(),
        _ => return None,
    })
}

/// Whether a dynamic reference names something [`generate`] makes.
pub fn is_catalogued(name: &str) -> bool {
    FAKE_NAMES.contains(&name) || ALIASES.iter().any(|(alias, _)| *alias == name)
}

fn username(dice: &mut Dice) -> String {
    format!(
        "{}.{}{}",
        dice.pick(FIRST),
        dice.pick(LAST),
        dice.below(100)
    )
}

fn domain(dice: &mut Dice) -> String {
    format!(
        "{}-{}.{}",
        dice.pick(DOMAINS),
        dice.chars(LOWER, 4),
        dice.pick(TLDS)
    )
}

fn email(dice: &mut Dice, host: Option<&str>) -> String {
    let user = username(dice);
    let host = host.map_or_else(|| domain(dice), str::to_owned);
    format!("{user}@{host}")
}

fn degrees(dice: &mut Dice, limit: u32) -> String {
    let value = i64::from(dice.below(limit * 20_000)) - i64::from(limit) * 10_000;
    format!("{:.4}", value as f64 / 10_000.0)
}

fn sentence(dice: &mut Dice) -> String {
    let words = 4 + dice.below(5) as usize;
    let mut text = dice.words(words);
    if let Some(first) = text.get(..1) {
        let upper = first.to_uppercase();
        text.replace_range(..1, &upper);
    }
    text.push('.');
    text
}
