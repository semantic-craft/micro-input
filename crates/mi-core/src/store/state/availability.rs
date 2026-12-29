use crate::store::*;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SystemLifecycle {
    Awake,
    Sleeping,
    Waking,
    CleanupFailed(String),
}

impl WorkbenchStore {
    pub(in crate::store) fn discovery_is_descriptor_only(&self) -> bool {
        self.resume_requires_explicit_connect
    }

    pub(in crate::store) fn require_awake(&self) -> Result<(), WorkbenchError> {
        if self.system_lifecycle == SystemLifecycle::Awake {
            Ok(())
        } else {
            Err(WorkbenchError::Routing(
                "系统睡眠或旧会话仍在释放，宿主输入已暂停".into(),
            ))
        }
    }
}
