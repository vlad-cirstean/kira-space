//go:build kiratest && production

package appboot

// A release build (`-tags production`) must never carry the insecure test cipher.
var _ = kiratestTagInProductionBuild
