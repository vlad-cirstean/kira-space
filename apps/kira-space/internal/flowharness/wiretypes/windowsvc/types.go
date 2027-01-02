// Package windowsvc is the test copy of the wire types of internal/windowsvc.
package windowsvc

type EnsureArgs struct {
	WindowKey string `json:"windowKey"`
}

type EnsureResult struct {
	Mode string `json:"mode"`
}

type SetModeArgs struct {
	WindowKey string `json:"windowKey"`
	Mode      string `json:"mode"`
}
