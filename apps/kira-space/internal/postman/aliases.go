package postman

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// aliasToFake maps Postman's `{{$name}}` spellings onto this app's `fake.` ones at import, mirroring api-core's ALIAS_TO_FAKE
// entry for entry (go-ts-api-parity.spec.ts reads this literal as text). A `$name` with no faker equivalent is absent and left verbatim.
var aliasToFake = map[string]string{
	"$guid":                 "fake.string.uuid",
	"$randomUUID":           "fake.string.uuid",
	"$timestamp":            "fake.date.timestamp",
	"$isoTimestamp":         "fake.date.iso",
	"$randomInt":            "fake.number.int",
	"$randomBoolean":        "fake.datatype.boolean",
	"$randomAlphaNumeric":   "fake.string.alphanumeric",
	"$randomColor":          "fake.color.human",
	"$randomHexColor":       "fake.color.rgbHex",
	"$randomFirstName":      "fake.person.firstName",
	"$randomLastName":       "fake.person.lastName",
	"$randomFullName":       "fake.person.fullName",
	"$randomNamePrefix":     "fake.person.prefix",
	"$randomNameSuffix":     "fake.person.suffix",
	"$randomJobTitle":       "fake.person.jobTitle",
	"$randomPhoneNumber":    "fake.phone.number",
	"$randomEmail":          "fake.internet.email",
	"$randomExampleEmail":   "fake.internet.exampleEmail",
	"$randomUserName":       "fake.internet.username",
	"$randomPassword":       "fake.internet.password",
	"$randomUrl":            "fake.internet.url",
	"$randomDomainName":     "fake.internet.domainName",
	"$randomDomainSuffix":   "fake.internet.domainSuffix",
	"$randomProtocol":       "fake.internet.protocol",
	"$randomIP":             "fake.internet.ipv4",
	"$randomIPV6":           "fake.internet.ipv6",
	"$randomMACAddress":     "fake.internet.mac",
	"$randomUserAgent":      "fake.internet.userAgent",
	"$randomSemver":         "fake.system.semver",
	"$randomCity":           "fake.location.city",
	"$randomCountry":        "fake.location.country",
	"$randomCountryCode":    "fake.location.countryCode",
	"$randomStreetAddress":  "fake.location.streetAddress",
	"$randomLatitude":       "fake.location.latitude",
	"$randomLongitude":      "fake.location.longitude",
	"$randomDatePast":       "fake.date.past",
	"$randomDateFuture":     "fake.date.future",
	"$randomDateRecent":     "fake.date.recent",
	"$randomMonth":          "fake.date.month",
	"$randomWeekday":        "fake.date.weekday",
	"$randomCompanyName":    "fake.company.name",
	"$randomCatchPhrase":    "fake.company.catchPhrase",
	"$randomProductName":    "fake.commerce.productName",
	"$randomDepartment":     "fake.commerce.department",
	"$randomPrice":          "fake.commerce.price",
	"$randomCurrencyCode":   "fake.finance.currencyCode",
	"$randomBankAccount":    "fake.finance.accountNumber",
	"$randomBitcoin":        "fake.finance.bitcoinAddress",
	"$randomWord":           "fake.word.sample",
	"$randomWords":          "fake.word.words",
	"$randomLoremWord":      "fake.lorem.word",
	"$randomLoremWords":     "fake.lorem.words",
	"$randomLoremSentence":  "fake.lorem.sentence",
	"$randomLoremParagraph": "fake.lorem.paragraph",
	"$randomLoremSlug":      "fake.lorem.slug",
	"$randomFileName":       "fake.system.fileName",
	"$randomFileExt":        "fake.system.fileExt",
	"$randomMimeType":       "fake.system.mimeType",
}

// rewriteAliases replaces every `{{$name}}` whose name is in aliasToFake with `{{fake.x.y}}`.
func rewriteAliases(s string) string {
	if !strings.Contains(s, "{{$") {
		return s
	}
	var b strings.Builder
	for i := 0; i < len(s); {
		open := strings.Index(s[i:], "{{$")
		if open < 0 {
			b.WriteString(s[i:])
			break
		}
		open += i
		end := strings.Index(s[open:], "}}")
		if end < 0 {
			b.WriteString(s[i:])
			break
		}
		end += open
		name := s[open+2 : end]
		b.WriteString(s[i:open])
		if fake, ok := aliasToFake[name]; ok {
			b.WriteString("{{" + fake + "}}")
		} else {
			b.WriteString(s[open : end+2])
		}
		i = end + 2
	}
	return b.String()
}

// rewriteRequestAliases applies rewriteAliases to every request field that can carry a `{{reference}}`. A collection variable's value stays
// out: export re-emits it from Variables, not Origin, so a rewrite would change an untouched collection's bytes.
func rewriteRequestAliases(r *model.SavedRequest) {
	r.URL = rewriteAliases(r.URL)
	r.Body = rewriteAliases(r.Body)
	r.Code = rewriteAliases(r.Code)
	for i := range r.Headers {
		r.Headers[i].Name = rewriteAliases(r.Headers[i].Name)
		r.Headers[i].Value = rewriteAliases(r.Headers[i].Value)
	}
	for i := range r.URLEncoded {
		r.URLEncoded[i].Name = rewriteAliases(r.URLEncoded[i].Name)
		r.URLEncoded[i].Value = rewriteAliases(r.URLEncoded[i].Value)
	}
	for i := range r.FormData {
		r.FormData[i].Name = rewriteAliases(r.FormData[i].Name)
		r.FormData[i].Value = rewriteAliases(r.FormData[i].Value)
	}
}
