// Command peer is the Go side of the macOS trials. It seals values with the app's own cipher, and it
// alone writes to the keychain: one item under a trial service name.
package main

import (
	"errors"
	"fmt"
	"os"
)

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "peer:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	switch {
	case len(args) == 1 && args[0] == "make":
		return makeItem()
	case len(args) == 1 && args[0] == "remove":
		return removeItem()
	case len(args) == 2 && args[0] == "vault":
		return vault(args[1])
	}
	return errors.New("usage: peer make | remove | vault <database>")
}
