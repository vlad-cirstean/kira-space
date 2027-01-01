//go:build kiratest && production

package main

// A release build (`-tags production`) must never carry the test calls.
var _ = kiratestTagInProductionBuild
