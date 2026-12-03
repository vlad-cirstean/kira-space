package testsupport

import (
	"context"
	"fmt"
	"net"
	"net/netip"
	"strconv"
	"testing"
	"time"

	mobycontainer "github.com/moby/moby/api/types/container"
	mobynetwork "github.com/moby/moby/api/types/network"
	"github.com/testcontainers/testcontainers-go"
	"github.com/testcontainers/testcontainers-go/wait"
	"github.com/twmb/franz-go/pkg/kadm"
	"github.com/twmb/franz-go/pkg/kgo"
	"github.com/twmb/franz-go/pkg/sasl/plain"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// The one exception to one container per adapter: SASL is a listener property fixed at boot, so this is a
// second single-node KRaft broker whose only client listener is SASL_PLAINTEXT/PLAIN with one baked-in
// user.
const (
	kafkaSaslUsername       = "kira"
	kafkaSaslPassword       = FixturePassword
	kafkaSaslClusterID      = "kira-sasl-test-cluster"
	kafkaSaslContainerPort  = "9095/tcp"
	kafkaSaslControllerPort = "9094/tcp"

	// KafkaSaslNoAclUsername/Password: a PLAIN principal with no ACLs once the authorizer is on (the
	// authenticated-but-refused principal, as in clickhouse, mongo and redis). Static: PLAIN has no dynamic
	// users. The password must not be a substring of another fixture identifier (matrix.go
	// FixturePassword), since the leak assertion substring-checks.
	KafkaSaslNoAclUsername = "kira_noacl"
	KafkaSaslNoAclPassword = "kira-noacl-pw"
)

// KafkaSaslFixture is the SASL_PLAINTEXT/PLAIN counterpart to KafkaFixture — used only by the
// complete matrix's kafka auth rows. Config is fields-mode with no credentials; a case sets
// Username/Password itself.
type KafkaSaslFixture struct {
	Config    model.ResolvedConnectionConfig
	Host      string
	Port      int
	container testcontainers.Container
}

var kafkaSaslMemo fixture[KafkaSaslFixture]

// StartKafkaSasl skips the test when Docker is unreachable, exactly like every other fixture in
// this package.
func StartKafkaSasl(t *testing.T) *KafkaSaslFixture {
	return kafkaSaslMemo.start(t, "kafka sasl container", startKafkaSasl)
}

// StopKafkaSasl terminates the memoized container, if one was ever started. Call once, from the
// test binary's own TestMain, after m.Run() returns — never from an individual test.
func StopKafkaSasl() {
	kafkaSaslMemo.stop(func(f *KafkaSaslFixture) { _ = f.container.Terminate(context.Background()) })
}

// pickFreeHostPort finds a currently-unused TCP port on the loopback interface. A small race
// window exists between closing this listener and the container binding the same port, the same
// one every "reserve a free port for later" pattern in Go accepts — acceptable here since this
// runs once per test binary, not per case.
func pickFreeHostPort() (int, error) {
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return 0, err
	}
	defer l.Close()
	return l.Addr().(*net.TCPAddr).Port, nil
}

func startKafkaSasl() (*KafkaSaslFixture, error) {
	ctx := context.Background()

	// The advertised listener has to name a port that is known *before* the broker's own
	// server.properties is generated from its env, which testcontainers' own random port mapping
	// cannot give us in time.
	hostPort, err := pickFreeHostPort()
	if err != nil {
		return nil, err
	}

	provider, err := testcontainers.NewDockerProvider()
	if err != nil {
		return nil, err
	}
	daemonHost, err := provider.DaemonHost(ctx)
	_ = provider.Close()
	if err != nil {
		return nil, err
	}

	saslPort, err := mobynetwork.ParsePort(kafkaSaslContainerPort)
	if err != nil {
		return nil, err
	}

	// One PlainLoginModule entry serves three roles: the broker's own identity for inter-broker traffic,
	// and each user_<name>=<password> is an accepted client credential. kira is the sole super user
	// (KAFKA_SUPER_USERS) so the authorizer changes nothing for it; kira_noacl gets no ACLs.
	jaas := fmt.Sprintf(
		`org.apache.kafka.common.security.plain.PlainLoginModule required username="%[1]s" password="%[2]s" user_%[1]s="%[2]s" user_%[3]s="%[4]s";`,
		kafkaSaslUsername, kafkaSaslPassword, KafkaSaslNoAclUsername, KafkaSaslNoAclPassword,
	)

	req := testcontainers.ContainerRequest{
		Image:        ImageFor("kafka", kafkaImage),
		ExposedPorts: []string{kafkaSaslContainerPort, kafkaSaslControllerPort},
		HostConfigModifier: func(hc *mobycontainer.HostConfig) {
			hc.PortBindings = mobynetwork.PortMap{
				saslPort: []mobynetwork.PortBinding{{HostIP: netip.IPv4Unspecified(), HostPort: strconv.Itoa(hostPort)}},
			}
		},
		Env: map[string]string{
			// The image's configure script hard-fails ("dub ensure KAFKA_OPTS") when
			// KAFKA_ADVERTISED_LISTENERS has a SASL_ scheme unless KAFKA_OPTS is set; the per-listener JAAS
			// config configures PLAIN, so any value satisfies it.
			"KAFKA_OPTS":                                 "-Dkira.kafka.matrix.sasl=true",
			"CLUSTER_ID":                                 kafkaSaslClusterID,
			"KAFKA_NODE_ID":                              "1",
			"KAFKA_PROCESS_ROLES":                        "broker,controller",
			"KAFKA_CONTROLLER_QUORUM_VOTERS":             "1@localhost:9094",
			"KAFKA_CONTROLLER_LISTENER_NAMES":            "CONTROLLER",
			"KAFKA_LISTENERS":                            "SASL_PLAINTEXT://0.0.0.0:9095,CONTROLLER://0.0.0.0:9094",
			"KAFKA_ADVERTISED_LISTENERS":                 fmt.Sprintf("SASL_PLAINTEXT://%s:%d", daemonHost, hostPort),
			"KAFKA_LISTENER_SECURITY_PROTOCOL_MAP":       "SASL_PLAINTEXT:SASL_PLAINTEXT,CONTROLLER:PLAINTEXT",
			"KAFKA_INTER_BROKER_LISTENER_NAME":           "SASL_PLAINTEXT",
			"KAFKA_SASL_ENABLED_MECHANISMS":              "PLAIN",
			"KAFKA_SASL_MECHANISM_INTER_BROKER_PROTOCOL": "PLAIN",
			// dub's env_to_props turns '_' into '.' and '__' into '_': the listener name SASL_PLAINTEXT
			// must be doubled or it becomes "sasl.plaintext" and the broker misses its JAAS config (boot
			// fails: "Could not find a 'KafkaServer' ... entry").
			"KAFKA_LISTENER_NAME_SASL__PLAINTEXT_PLAIN_SASL_JAAS_CONFIG": jaas,
			// KF-4(a)/(d)'s own findings, same as the PLAINTEXT fixture: a single-node cluster needs
			// its own replication/ISR floors, and auto-created topics would pollute later tests.
			"KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR":         "1",
			"KAFKA_TRANSACTION_STATE_LOG_REPLICATION_FACTOR": "1",
			"KAFKA_TRANSACTION_STATE_LOG_MIN_ISR":            "1",
			"KAFKA_AUTO_CREATE_TOPICS_ENABLE":                "false",
			// KRaft uses StandardAuthorizer. kira is the sole super user; others (kira_noacl) are denied by
			// default. User:ANONYMOUS must also be super: the PLAINTEXT CONTROLLER listener authenticates
			// KRaft quorum traffic as ANONYMOUS, else boot fails ("ClusterAuthorizationException"); that
			// listener is never client-exposed.
			"KAFKA_AUTHORIZER_CLASS_NAME": "org.apache.kafka.metadata.authorizer.StandardAuthorizer",
			"KAFKA_SUPER_USERS":           "User:" + kafkaSaslUsername + ";User:ANONYMOUS",
		},
		WaitingFor: wait.ForLog("(?i)Kafka Server started").AsRegexp().WithStartupTimeout(kafkaStartupTimeout),
	}
	container, err := testcontainers.GenericContainer(ctx, testcontainers.GenericContainerRequest{
		ContainerRequest: req,
		Started:          true,
	})
	if err != nil {
		return nil, fmt.Errorf("start kafka sasl: %w", err)
	}

	// The log line precedes the advertised listener serving; see waitKafkaBrokerReady.
	client, err := kgo.NewClient(
		kgo.SeedBrokers(fmt.Sprintf("%s:%d", daemonHost, hostPort)),
		kgo.SASL(plain.Auth{User: kafkaSaslUsername, Pass: kafkaSaslPassword}.AsMechanism()),
	)
	if err != nil {
		_ = container.Terminate(ctx)
		return nil, fmt.Errorf("kafka sasl readiness client: %w", err)
	}
	err = waitKafkaBrokerReady(ctx, client)
	client.Close()
	if err != nil {
		_ = container.Terminate(ctx)
		return nil, fmt.Errorf("kafka sasl broker not ready: %w", err)
	}

	now := time.Now().UTC().Format(time.RFC3339Nano)
	cfg := model.ResolvedConnectionConfig{
		ID: "test-kafka-sasl", SortOrder: 0, CreatedAt: now, UpdatedAt: now,
		Name: "Test Kafka SASL", Kind: "kafka", Color: "orange", Mode: "fields", ReadOnly: false,
		Host: Strp(daemonHost), Port: intp(hostPort), Options: map[string]any{},
	}
	return &KafkaSaslFixture{Config: cfg, Host: daemonHost, Port: hostPort, container: container}, nil
}

// CreateTopicSasl dials a short-lived authenticated kadm client: kafka.go's CreateTopic needs a
// KafkaFixture's Admin, which this fixture lacks (its Config carries no credentials).
func CreateTopicSasl(t *testing.T, f *KafkaSaslFixture, name string) {
	t.Helper()
	client, err := kgo.NewClient(
		kgo.SeedBrokers(fmt.Sprintf("%s:%d", f.Host, f.Port)),
		kgo.SASL(plain.Auth{User: kafkaSaslUsername, Pass: kafkaSaslPassword}.AsMechanism()),
	)
	if err != nil {
		t.Fatalf("CreateTopicSasl: dial: %v", err)
	}
	defer client.Close()
	admin := kadm.NewClient(client)
	if _, err := admin.CreateTopics(context.Background(), 1, 1, nil, name); err != nil {
		t.Fatalf("CreateTopicSasl %s: %v", name, err)
	}
}
