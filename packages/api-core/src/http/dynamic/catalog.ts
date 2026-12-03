// The eager half of the dynamic-value vocabulary: names only, importing nothing from
// `@faker-js/faker`, so a static import (by the live-preview chip) pulls neither faker nor its
// generators into the boot bundle.
export const DYNAMIC_NAMES = [
  '$guid',
  '$randomUUID',
  '$timestamp',
  '$isoTimestamp',
  '$randomInt',
  '$randomBoolean',
  '$randomAlphaNumeric',
  '$randomColor',
  '$randomHexColor',
  '$randomFirstName',
  '$randomLastName',
  '$randomFullName',
  '$randomNamePrefix',
  '$randomNameSuffix',
  '$randomJobTitle',
  '$randomPhoneNumber',
  '$randomEmail',
  '$randomExampleEmail',
  '$randomUserName',
  '$randomPassword',
  '$randomUrl',
  '$randomDomainName',
  '$randomDomainSuffix',
  '$randomProtocol',
  '$randomIP',
  '$randomIPV6',
  '$randomMACAddress',
  '$randomUserAgent',
  '$randomSemver',
  '$randomCity',
  '$randomCountry',
  '$randomCountryCode',
  '$randomStreetAddress',
  '$randomLatitude',
  '$randomLongitude',
  '$randomDatePast',
  '$randomDateFuture',
  '$randomDateRecent',
  '$randomMonth',
  '$randomWeekday',
  '$randomCompanyName',
  '$randomCatchPhrase',
  '$randomProductName',
  '$randomDepartment',
  '$randomPrice',
  '$randomCurrencyCode',
  '$randomBankAccount',
  '$randomBitcoin',
  '$randomWord',
  '$randomWords',
  '$randomLoremWord',
  '$randomLoremWords',
  '$randomLoremSentence',
  '$randomLoremParagraph',
  '$randomLoremSlug',
  '$randomFileName',
  '$randomFileExt',
  '$randomMimeType',
] as const;

export type DynamicName = (typeof DYNAMIC_NAMES)[number];

// A name added here with no entry there fails `tsc` with a missing-property error; an entry there
// with a key not here fails with an excess-property error.
const DYNAMIC_NAME_SET: ReadonlySet<string> = new Set(DYNAMIC_NAMES);

export function isDynamicName(name: string): name is DynamicName {
  return DYNAMIC_NAME_SET.has(name);
}

// `$timestamp`/`$isoTimestamp` are the namespace's only two non-faker entries
// (`fake.date.timestamp`/`fake.date.iso`): they read the clock, not the RNG, and faker has no path
// for them, but a user reaching for date/time generators would look for them here.
export const FAKE_NAMES = [
  'fake.string.uuid',
  'fake.date.timestamp',
  'fake.date.iso',
  'fake.number.int',
  'fake.datatype.boolean',
  'fake.string.alphanumeric',
  'fake.color.human',
  'fake.color.rgbHex',
  'fake.person.firstName',
  'fake.person.lastName',
  'fake.person.fullName',
  'fake.person.prefix',
  'fake.person.suffix',
  'fake.person.jobTitle',
  'fake.phone.number',
  'fake.internet.email',
  'fake.internet.exampleEmail',
  'fake.internet.username',
  'fake.internet.password',
  'fake.internet.url',
  'fake.internet.domainName',
  'fake.internet.domainSuffix',
  'fake.internet.protocol',
  'fake.internet.ipv4',
  'fake.internet.ipv6',
  'fake.internet.mac',
  'fake.internet.userAgent',
  'fake.system.semver',
  'fake.location.city',
  'fake.location.country',
  'fake.location.countryCode',
  'fake.location.streetAddress',
  'fake.location.latitude',
  'fake.location.longitude',
  'fake.date.past',
  'fake.date.future',
  'fake.date.recent',
  'fake.date.month',
  'fake.date.weekday',
  'fake.company.name',
  'fake.company.catchPhrase',
  'fake.commerce.productName',
  'fake.commerce.department',
  'fake.commerce.price',
  'fake.finance.currencyCode',
  'fake.finance.accountNumber',
  'fake.finance.bitcoinAddress',
  'fake.word.sample',
  'fake.word.words',
  'fake.lorem.word',
  'fake.lorem.words',
  'fake.lorem.sentence',
  'fake.lorem.paragraph',
  'fake.lorem.slug',
  'fake.system.fileName',
  'fake.system.fileExt',
  'fake.system.mimeType',
] as const;

export type FakeName = (typeof FAKE_NAMES)[number];

const FAKE_NAME_SET: ReadonlySet<string> = new Set(FAKE_NAMES);

export function isFakeName(name: string): name is FakeName {
  return FAKE_NAME_SET.has(name);
}

export const ALIAS_TO_FAKE: Record<DynamicName, FakeName> = {
  $guid: 'fake.string.uuid',
  $randomUUID: 'fake.string.uuid',
  $timestamp: 'fake.date.timestamp',
  $isoTimestamp: 'fake.date.iso',
  $randomInt: 'fake.number.int',
  $randomBoolean: 'fake.datatype.boolean',
  $randomAlphaNumeric: 'fake.string.alphanumeric',
  $randomColor: 'fake.color.human',
  $randomHexColor: 'fake.color.rgbHex',
  $randomFirstName: 'fake.person.firstName',
  $randomLastName: 'fake.person.lastName',
  $randomFullName: 'fake.person.fullName',
  $randomNamePrefix: 'fake.person.prefix',
  $randomNameSuffix: 'fake.person.suffix',
  $randomJobTitle: 'fake.person.jobTitle',
  $randomPhoneNumber: 'fake.phone.number',
  $randomEmail: 'fake.internet.email',
  $randomExampleEmail: 'fake.internet.exampleEmail',
  $randomUserName: 'fake.internet.username',
  $randomPassword: 'fake.internet.password',
  $randomUrl: 'fake.internet.url',
  $randomDomainName: 'fake.internet.domainName',
  $randomDomainSuffix: 'fake.internet.domainSuffix',
  $randomProtocol: 'fake.internet.protocol',
  $randomIP: 'fake.internet.ipv4',
  $randomIPV6: 'fake.internet.ipv6',
  $randomMACAddress: 'fake.internet.mac',
  $randomUserAgent: 'fake.internet.userAgent',
  $randomSemver: 'fake.system.semver',
  $randomCity: 'fake.location.city',
  $randomCountry: 'fake.location.country',
  $randomCountryCode: 'fake.location.countryCode',
  $randomStreetAddress: 'fake.location.streetAddress',
  $randomLatitude: 'fake.location.latitude',
  $randomLongitude: 'fake.location.longitude',
  $randomDatePast: 'fake.date.past',
  $randomDateFuture: 'fake.date.future',
  $randomDateRecent: 'fake.date.recent',
  $randomMonth: 'fake.date.month',
  $randomWeekday: 'fake.date.weekday',
  $randomCompanyName: 'fake.company.name',
  $randomCatchPhrase: 'fake.company.catchPhrase',
  $randomProductName: 'fake.commerce.productName',
  $randomDepartment: 'fake.commerce.department',
  $randomPrice: 'fake.commerce.price',
  $randomCurrencyCode: 'fake.finance.currencyCode',
  $randomBankAccount: 'fake.finance.accountNumber',
  $randomBitcoin: 'fake.finance.bitcoinAddress',
  $randomWord: 'fake.word.sample',
  $randomWords: 'fake.word.words',
  $randomLoremWord: 'fake.lorem.word',
  $randomLoremWords: 'fake.lorem.words',
  $randomLoremSentence: 'fake.lorem.sentence',
  $randomLoremParagraph: 'fake.lorem.paragraph',
  $randomLoremSlug: 'fake.lorem.slug',
  $randomFileName: 'fake.system.fileName',
  $randomFileExt: 'fake.system.fileExt',
  $randomMimeType: 'fake.system.mimeType',
};

// Only the first call in a session (a send that references a dynamic value, or the reference
// dialog's own open) pays the parse.
let generatorPromise: Promise<(name: string) => string | null> | null = null;

async function loadGenerators(): Promise<(name: string) => string | null> {
  const { generate } = await import('./generators');
  // `generate` itself accepts both spellings — a `$name` (resolved through ALIAS_TO_FAKE) and a
  // `fake.` name directly — so this wrapper needs no branch of its own beyond what `generate`
  // already returns.
  return (name: string): string | null => generate(name);
}

/** D2's callback, resolved once per session and reused thereafter. */
export function loadDynamicGenerator(): Promise<(name: string) => string | null> {
  generatorPromise ??= loadGenerators().catch((e: unknown) => {
    generatorPromise = null;
    throw e;
  });
  return generatorPromise;
}
