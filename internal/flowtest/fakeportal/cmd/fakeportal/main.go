// Command fakeportal answers the desktop portal's file chooser on a private session bus, so the
// app's own picker runs where no desktop does. Each dialog takes its answer from the file named by
// the first argument (a path; empty or missing means cancelled) and is printed as one JSON line.
package main

import (
	"encoding/json"
	"fmt"
	"net/url"
	"os"
	"strings"

	"github.com/godbus/dbus/v5"
	"github.com/godbus/dbus/v5/prop"
)

const (
	name    = "org.freedesktop.portal.Desktop"
	path    = dbus.ObjectPath("/org/freedesktop/portal/desktop")
	chooser = "org.freedesktop.portal.FileChooser"
)

type portal struct {
	conn   *dbus.Conn
	answer string
}

// OpenFile is the portal's method: the caller listens on the request path before it calls.
func (p *portal) OpenFile(sender dbus.Sender, _, title string, options map[string]dbus.Variant) (dbus.ObjectPath, *dbus.Error) {
	token, _ := options["handle_token"].Value().(string)
	caller := strings.ReplaceAll(strings.TrimPrefix(string(sender), ":"), ".", "_")
	handle := dbus.ObjectPath(fmt.Sprintf("%s/request/%s/%s", path, caller, token))

	directory, _ := options["directory"].Value().(bool)
	_ = json.NewEncoder(os.Stdout).Encode(map[string]any{"title": title, "directory": directory})

	code, results := uint32(1), map[string]dbus.Variant{}
	if picked, err := os.ReadFile(p.answer); err == nil && len(picked) > 0 {
		uri := url.URL{Scheme: "file", Path: strings.TrimSpace(string(picked))}
		code, results = 0, map[string]dbus.Variant{"uris": dbus.MakeVariant([]string{uri.String()})}
	}
	// After the reply, as a real dialog answers.
	go func() {
		_ = p.conn.Emit(handle, "org.freedesktop.portal.Request.Response", code, results)
	}()
	return handle, nil
}

func run(answer string) error {
	conn, err := dbus.ConnectSessionBus()
	if err != nil {
		return err
	}
	if err := conn.Export(&portal{conn: conn, answer: answer}, path, chooser); err != nil {
		return err
	}
	if _, err := prop.Export(conn, path, prop.Map{chooser: {"version": {Value: uint32(4)}}}); err != nil {
		return err
	}
	reply, err := conn.RequestName(name, dbus.NameFlagDoNotQueue)
	if err != nil {
		return err
	}
	if reply != dbus.RequestNameReplyPrimaryOwner {
		return fmt.Errorf("%s has an owner", name)
	}
	fmt.Println(`{"ready":true}`)
	<-conn.Context().Done()
	return nil
}

func main() {
	if len(os.Args) != 2 {
		fmt.Fprintln(os.Stderr, "usage: fakeportal <answer-file>")
		os.Exit(2)
	}
	if err := run(os.Args[1]); err != nil {
		fmt.Fprintln(os.Stderr, "fakeportal:", err)
		os.Exit(1)
	}
}
