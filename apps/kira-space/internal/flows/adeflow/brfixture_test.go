package adeflow_test

import (
	"regexp"
)

// brFixture: two repos (api, web) and a task on them, for flows needing a task with branches.

var (
	nanoFolder = regexp.MustCompile(`^wt_[0-9a-hjkmnp-tv-z]{10}$`)
)
