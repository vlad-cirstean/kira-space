// Package proto is the kira-runner wire protocol: handshake on the raw link, length-prefixed CBOR
// frames, and the smux multiplexing that follows the handshake. Its only Kira import is the stdlib
// frame prefix, internal/lenframe.
package proto

import (
	"errors"
	"fmt"
	"reflect"
)

// Message type ids, carried as map key "t". Ranges: 1-15 handshake and errors, 16-31 sessions,
// 32-63 file ops, 64-95 git, 96-99 MCP, 100-101 stop. Later Parts add entries to the init list
// below and ids here.
const (
	TypeHello       uint = 1
	TypeHelloAck    uint = 2
	TypeHelloReject uint = 3
	TypeError       uint = 4
)

// Head is embedded by every message. Marshal sets T; decoded messages carry it.
type Head struct {
	T uint `cbor:"t"`
}

func (h *Head) head() *Head { return h }

// Message is a pointer to a registered message struct embedding Head.
type Message interface{ head() *Head }

// Type returns the message type id.
func Type(m Message) uint { return m.head().T }

// HostInfo describes the host a runner serves.
type HostInfo struct {
	OS   string `cbor:"os"`
	Arch string `cbor:"arch"`
	UID  int    `cbor:"uid"`
	Home string `cbor:"home"`
}

// Hello opens the handshake: the client speaks every proto in [MinProto, Proto].
type Hello struct {
	Head
	Proto       uint   `cbor:"proto"`
	MinProto    uint   `cbor:"minProto"`
	KiraVersion string `cbor:"kiraVersion"`
}

// HelloAck accepts a Hello. Proto is the one proto the runner speaks.
type HelloAck struct {
	Head
	Proto         uint     `cbor:"proto"`
	RunnerVersion string   `cbor:"runnerVersion"`
	Host          HostInfo `cbor:"host"`
}

// HelloReject refuses a Hello. Supported is [min, max] of what the runner speaks.
type HelloReject struct {
	Head
	Reason    string  `cbor:"reason"`
	Supported [2]uint `cbor:"supported"`
}

// Error codes.
const CodeUnsupported = "unsupported"

// Error answers a request that failed. ReqID is the request's id, 0 when none applies.
type Error struct {
	Head
	Code    string `cbor:"code"`
	Message string `cbor:"message"`
	ReqID   uint   `cbor:"id,omitempty"`
}

// Error implements error, so a received Error can be returned as one.
func (e *Error) Error() string { return fmt.Sprintf("runner error %s: %s", e.Code, e.Message) }

// UnknownTypeError reports a well-formed frame whose type id is not registered. The frame is
// consumed, so the link stays usable; answer it with Reply.
type UnknownTypeError struct{ T uint }

func (e *UnknownTypeError) Error() string {
	return fmt.Sprintf("runner proto: unknown message type %d", e.T)
}

// Reply is the Error{unsupported} the peer gets for this frame.
func (e *UnknownTypeError) Reply() *Error {
	return &Error{Code: CodeUnsupported, Message: e.Error()}
}

type descriptor struct {
	id  uint
	typ reflect.Type
}

var (
	byID   = map[uint]descriptor{}
	byType = map[reflect.Type]descriptor{}
)

func register[T any, P interface {
	*T
	Message
}](id uint) {
	typ := reflect.TypeFor[T]()
	if _, dup := byID[id]; dup {
		panic(fmt.Sprintf("runner proto: duplicate message id %d", id))
	}
	d := descriptor{id: id, typ: typ}
	byID[id] = d
	byType[typ] = d
}

func init() {
	register[Hello](TypeHello)
	register[HelloAck](TypeHelloAck)
	register[HelloReject](TypeHelloReject)
	register[Error](TypeError)
	register[Spawn](TypeSpawn)
	register[Spawned](TypeSpawned)
	register[Attach](TypeAttach)
	register[Detach](TypeDetach)
	register[Ack](TypeAck)
	register[Input](TypeInput)
	register[Resize](TypeResize)
	register[Signal](TypeSignal)
	register[List](TypeList)
	register[SessionList](TypeSessionList)
	register[Record](TypeRecord)
	register[Detached](TypeDetached)
	register[HookReply](TypeHookReply)
	register[HookEnv](TypeHookEnv)
	register[HookEnvReply](TypeHookEnvReply)
	register[Forget](TypeForget)
	register[Forgotten](TypeForgotten)
	register[Debug](TypeDebug)
	register[DebugInfo](TypeDebugInfo)
	register[FileStat](TypeFileStat)
	register[FileStatus](TypeFileStatus)
	register[FileRead](TypeFileRead)
	register[FileData](TypeFileData)
	register[FileList](TypeFileList)
	register[FileEntries](TypeFileEntries)
	register[FileWrite](TypeFileWrite)
	register[FileRemove](TypeFileRemove)
	register[FileRename](TypeFileRename)
	register[FileDone](TypeFileDone)
	register[FileWatch](TypeFileWatch)
	register[FileWatching](TypeFileWatching)
	register[FileChange](TypeFileChange)
	register[GitExec](TypeGitExec)
	register[GitResult](TypeGitResult)
	register[PackStream](TypePackStream)
	register[PackReady](TypePackReady)
	register[BridgeOpen](TypeBridgeOpen)
	register[Serve](TypeServe)
	register[Served](TypeServed)
	register[RoutedOp](TypeRoutedOp)
	register[OpStep](TypeOpStep)
	register[OpDone](TypeOpDone)
	register[OpStatus](TypeOpStatus)
	register[OpList](TypeOpList)
	register[MCPEnv](TypeMCPEnv)
	register[MCPEnvReply](TypeMCPEnvReply)
	register[MCPDial](TypeMCPDial)
	register[MCPReady](TypeMCPReady)
	register[StopAll](TypeStopAll)
	register[StoppedAll](TypeStoppedAll)
}

var errNotRegistered = errors.New("runner proto: message type not registered")
