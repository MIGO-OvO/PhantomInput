use thiserror::Error;

#[derive(Debug, Error)]
pub enum PhantomError {
    #[error("无效的目标窗口句柄: {0}")]
    InvalidWindow(isize),

    #[error("权限不足 (UIPI 隔离): {0}")]
    ElevationRequired(String),

    #[error("输入引擎不可用: {0}")]
    BackendUnavailable(String),

    #[error("输入发送失败: {0}")]
    InputFailed(String),

    #[error("宏校验失败: {0}")]
    ValidationError(String),

    #[error("任务状态错误: {0}")]
    SchedulerError(String),

    #[error("存储错误: {0}")]
    StorageError(String),
}
