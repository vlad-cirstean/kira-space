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

// SASL is fixed at boot: this second broker's only client listener is SASL_PLAINTEXT/PLAIN, one
// baked-in user.
const (
	kafkaSaslUsername       = "kira"
	kafkaSaslPassword       = FixturePassword
	kafkaSaslClusterID      = "kira-sasl-test-cluster"
	kafkaSaslContainerPort  = "9095/tcp"
	kafkaSaslControllerPort = "9094/tcp"

	// KafkaSaslNoAclUsername/Password: PLAIN principal without ACLs; password must not substring
	// another fixture identifier.
	KafkaSaslNoAclUsername = "kira_noacl"
	KafkaSaslNoAclPassword = "kira-noacl-pw"
)

// KafkaSaslFixture is KafkaFixture's SASL_PLAINTEXT/PLAIN counterpart for matrix auth rows; cases
// set Username/Password.
type KafkaSaslFixture struct {
	Config    model.ResolvedConnectionConfig
	Host      string
	Port      int
	container testcontainers.Container
}

var kafkaSaslMemo fixture[KafkaSaslFixture]

// StartKafkaSasl skips the test when Docker is unreachable.
func StartKafkaSasl(t *testing.T) *KafkaSaslFixture {
	return kafkaSaslMemo.start(t, "kafka sasl container", startKafkaSasl)
}

// StopKafkaSasl terminates the memoized container; call once from TestMain after m.Run().
func StopKafkaSasl() {
	kafkaSaslMemo.stop(func(f *KafkaSaslFixture) { _ = f.container.Terminate(context.Background()) })
}

// pickFreeHostPort finds an unused loopback port; the small close-to-bind race is accepted.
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

	// Advertised listener needs a port known before env-generated server.properties; random mapping
	// is too late.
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

	// PlainLoginModule holds the inter-broker identity and each user_<name>=<password>; kira is the
	// only super user.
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
			// The configure script hard-fails ("dub ensure KAFKA_OPTS") for SASL_ listeners without
			// KAFKA_OPTS; any value works.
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
			// dub's env_to_props maps '_' to '.' and '__' to '_': double SASL_PLAINTEXT or the
			// broker misses its JAAS config.
			"KAFKA_LISTENER_NAME_SASL__PLAINTEXT_PLAIN_SASL_JAAS_CONFIG": jaas,
			// A single-node cluster needs its own replication/ISR floors; auto-created topics would
			// pollute later tests.
			"KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR":         "1",
			"KAFKA_TRANSACTION_STATE_LOG_REPLICATION_FACTOR": "1",
			"KAFKA_TRANSACTION_STATE_LOG_MIN_ISR":            "1",
			"KAFKA_AUTO_CREATE_TOPICS_ENABLE":                "false",
			// User:ANONYMOUS must be super too: the CONTROLLER listener authenticates quorum
			// traffic as ANONYMOUS, else boot fails.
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

// CreateTopicSasl dials a short-lived authenticated kadm client, since this fixture lacks the Admin
// CreateTopic needs.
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
