use kira_runner_daemon::runtime::Starter;

#[tokio::test(flavor = "multi_thread")]
async fn children_start_on_one_thread_that_a_panic_does_not_end()
-> Result<(), Box<dyn std::error::Error>> {
    let starter = Starter::new(tokio::runtime::Handle::current())?;
    let id = || std::thread::current().id();
    let first = starter.run(id).await?;
    let panicked: Result<(), _> = starter
        .run(|| std::panic::resume_unwind(Box::new(())))
        .await;
    assert!(panicked.is_err());
    assert_eq!(starter.run(id).await?, first);
    assert_ne!(first, id());
    Ok(())
}
