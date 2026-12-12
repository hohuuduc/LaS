'use strict';

const $ = id => document.getElementById(id);
const toolbar = $('toolbar');
const main = $('main');
const audio = $('audio');
const dialog = $('rename');
const deleteDialog = $('delete-recording-dialog');
const tooltip = $('tooltip');
const assistantMarkdown = new globalThis.markdownit({ html: false, breaks: true, linkify: true });
assistantMarkdown.validateLink = url => /^https?:\/\//i.test(url);
assistantMarkdown.renderer.rules.link_open = (tokens, index, options, env, renderer) => {
  tokens[index].attrSet('target', '_blank');
  tokens[index].attrSet('rel', 'noopener noreferrer');
  return renderer.renderToken(tokens, index, options);
};
// Render image descriptions without fetching resources named by the model.
assistantMarkdown.renderer.rules.image = (tokens, index, options, env, renderer) =>
  assistantMarkdown.utils.escapeHtml(renderer.renderInlineAsText(tokens[index].children, options, env));
assistantMarkdown.renderer.rules.table_open = () => '<div class="assistant-table"><table>\n';
assistantMarkdown.renderer.rules.table_close = () => '</table></div>\n';
const renderedAssistantText = new WeakMap();
const messages = {
  skip: ["Đến nội dung", "Skip to content"],
  controls: ["Điều khiển", "Controls"],
  renameSpeaker: ["Đổi tên người nói", "Rename speaker"],
  displayName: ["Tên hiển thị", "Display name"],
  cancel: ["Hủy", "Cancel"],
  saveName: ["Lưu tên", "Save name"],
  connectionError: ["Không kết nối được với LaS.", "Could not connect to LaS."],
  retry: ["Thử lại", "Retry"],
  systemAudio: ["Âm thanh hệ thống", "System audio"],
  microphone: ["Micrô", "Microphone"],
  bothAudioSources: ["Hệ thống và micrô", "System and microphone"],
  audioSource: ["Nguồn âm thanh", "Audio source"],
  currentAudioSource: ["Nguồn âm thanh: {source}", "Audio source: {source}"],
  systemAudioDescription: ["Loa hoặc tai nghe mặc định", "Default speakers or headphones"],
  microphoneDescription: ["Micrô mặc định của Windows", "Default Windows microphone"],
  bothAudioSourcesDescription: ["Thu đồng thời âm thanh hệ thống và micrô mặc định", "Record system audio and the default microphone together"],
  library: ["Thư viện", "Library"],
  start: ["Bắt đầu ghi", "Start recording"],
  liveTranscript: ["Lời thoại trực tiếp", "Live transcript"],
  connecting: ["Đang kết nối với LaS…", "Connecting to LaS…"],
  loadingModel: ["Đang nạp mô hình nhận dạng…", "Loading the speech recognition model…"],
  whileLoading: ["Bạn vẫn có thể mở thư viện trong lúc chờ.", "You can open the library while you wait."],
  cantStart: ["Chưa thể bắt đầu ghi", "Unable to start recording"],
  checkApp: ["Kiểm tra LaS.exe đang chạy.", "Check that LaS.exe is running."],
  ready: ["Sẵn sàng ghi âm", "Ready to record"],
  readyHint: ["Phát nội dung qua loa hoặc tai nghe mặc định của Windows, rồi bấm Bắt đầu ghi.", "Play audio through your default Windows speakers or headphones, then select Start recording."],
  microphoneReadyHint: ["Bấm Bắt đầu ghi, rồi nói vào micrô mặc định của Windows.", "Select Start recording, then speak into your default Windows microphone."],
  bothAudioSourcesReadyHint: ["Bấm Bắt đầu ghi để thu âm thanh hệ thống cùng với micrô mặc định của Windows.", "Select Start recording to capture system audio and your default Windows microphone together."],
  startError: ["Không thể bắt đầu ghi.", "Could not start recording."],
  recordedDuration: ["Thời lượng đã thu", "Recorded duration"],
  finish: ["Kết thúc", "Finish"],
  waitingAudio: ["Đang chờ âm thanh hệ thống…", "Waiting for system audio…"],
  waitingMicrophone: ["Đang chờ âm thanh từ micrô…", "Waiting for microphone audio…"],
  waitingBothAudioSources: ["Đang chờ âm thanh từ hệ thống hoặc micrô…", "Waiting for audio from the system or microphone…"],
  finalizing: ["Đang hoàn thiện lời thoại", "Finalizing transcript"],
  paused: ["Đã tạm dừng", "Paused"],
  recording: ["Đang ghi", "Recording"],
  resume: ["Tiếp tục", "Resume"],
  pause: ["Tạm dừng", "Pause"],
  finalizingWait: ["Đang hoàn thiện lời thoại…", "Finalizing transcript…"],
  streamDisconnected: ["Mất kết nối với lời thoại. Đang kết nối lại…", "Lost the transcript connection. Reconnecting…"],
  captureUpdateError: ["Không thể cập nhật phiên ghi.", "Could not update the recording session."],
  captureFinishError: ["Chưa xác nhận được lệnh kết thúc.", "Could not confirm that recording stopped."],
  archiveError: ["Lưu trữ thất bại.", "Could not archive the recording."],
  finalizeError: ["Không thể hoàn thiện lời thoại.", "Could not finalize the transcript."],
  newRecording: ["Ghi mới", "New recording"],
  playPosition: ["Vị trí phát trên tổng thời lượng", "Playback position and total duration"],
  seek: ["Tua bản ghi", "Seek in recording"],
  rate: ["Tốc độ phát", "Playback speed"],
  volume: ["Âm lượng", "Volume"],
  volumeLevel: ["Mức âm lượng", "Volume level"],
  unknownSpeaker: ["Chưa xác định", "Unknown speaker"],
  unnamedSpeaker: ["Người nói {number}", "Speaker {number}"],
  archived: ["Đã lưu trữ", "Archived"],
  archiveBusy: ["Đang lưu trữ…", "Archiving…"],
  archive: ["Lưu trữ bản ghi", "Archive recording"],
  deleteRecording: ["Xóa bản ghi", "Delete recording"],
  deleteRecordingHeading: ["Xóa vĩnh viễn bản ghi?", "Permanently delete this recording?"],
  deleteRecordingDescription: ["Âm thanh và lời thoại sẽ bị xóa vĩnh viễn.", "The audio and transcript will be permanently deleted."],
  deleteRecordingConfirm: ["Xóa vĩnh viễn", "Delete permanently"],
  deleteRecordingBusy: ["Đang xóa…", "Deleting…"],
  deleteRecordingSuccess: ["Đã xóa bản ghi.", "Recording deleted."],
  deleteRecordingRetry: ["Không thể xóa bản ghi. Hãy thử lại.", "Could not delete the recording. Try again."],
  deleteRecordingUnarchived: ["Chỉ có thể xóa bản ghi đã lưu trữ.", "Only archived recordings can be deleted."],
  rawTranscript: ["Lời thoại gốc", "Raw transcript"],
  transcript: ["Lời thoại", "Transcript"],
  temporary: ["Bản tạm · giữ đến khi đóng LaS", "Temporary · kept until LaS closes"],
  showFormatted: ["Xem bản đã định dạng", "Show formatted transcript"],
  showRaw: ["Xem bản gốc", "Show raw transcript"],
  renamePerson: ["Đổi tên {name}", "Rename {name}"],
  playFrom: ["Phát từ {stamp}", "Play from {stamp}"],
  emptyRaw: ["Bản ghi không có lời thoại gốc", "No raw transcript for this recording"],
  emptyTranscript: ["Bản ghi không có lời thoại", "No transcript for this recording"],
  emptyTranscriptHint: ["Bạn vẫn có thể nghe lại âm thanh đã thu.", "You can still play the recorded audio."],
  play: ["Phát", "Play"],
  pausePlayback: ["Tạm dừng phát", "Pause playback"],
  elapsedOfTotal: ["{position} trên {duration}", "{position} of {duration}"],
  playError: ["Không thể phát âm thanh. Hãy mở lại bản ghi để thử lại.", "Could not play audio. Reopen the recording to try again."],
  audioLoadError: ["Không thể tải âm thanh. Hãy mở lại bản ghi để thử lại.", "Could not load audio. Reopen the recording to try again."],
  archivedRefreshError: ["Đã lưu trữ. Chưa thể tải lại thông tin bản ghi.", "The recording was archived. Its details could not be reloaded."],
  enterName: ["Nhập tên người nói.", "Enter a speaker name."],
  nameRefreshError: ["Đã lưu tên. Chưa thể tải lại thông tin bản ghi.", "The name was saved. The recording details could not be reloaded."],
  renameError: ["Không thể đổi tên.", "Could not rename the speaker."],
  back: ["Quay lại", "Back"],
  search: ["Tìm theo ngày hoặc người nói", "Search by date or speaker"],
  recordingFilters: ["Bộ lọc bản ghi", "Recording filters"],
  allRecordings: ["Tất cả bản ghi", "All recordings"],
  retention: ["Tất cả bản ghi tại đây sẽ tự động bị xóa sau khi đóng ứng dụng. Hãy lưu trữ những bản ghi quan trọng. Các bản đã lưu trữ được giữ lại.", "Temporary recordings are deleted when LaS closes. Archive important recordings to keep them."],
  archiveRetry: ["Lưu trữ thất bại. Chọn biểu tượng Lưu trữ để thử lại.", "Could not archive the recording. Select the archive icon to try again."],
  archiveSuccess: ["Đã lưu trữ bản ghi.", "Recording archived."],
  loadingRecordings: ["Đang tải bản ghi…", "Loading recordings…"],
  libraryError: ["Không thể tải thư viện", "Could not load the library"],
  noResults: ["Không tìm thấy bản ghi", "No recordings found"],
  noResultsHint: ["Hãy thử một ngày hoặc tên người nói khác.", "Try a different date or speaker name."],
  emptyArchive: ["Chưa có bản ghi đã lưu trữ", "No archived recordings yet"],
  emptyArchiveHint: ["Chọn biểu tượng Lưu trữ bên cạnh một bản ghi trong thẻ Tất cả bản ghi.", "Select the archive icon next to a recording in the All recordings tab."],
  emptyLibrary: ["Thư viện chưa có bản ghi", "No recordings in the library yet"],
  emptyLibraryHint: ["Bản ghi sẽ xuất hiện sau khi hoàn thiện lời thoại.", "Recordings appear after the transcript is finalized."],
  recordingDate: ["Ngày ghi", "Recording date"],
  startTime: ["Giờ bắt đầu", "Start time"],
  duration: ["Thời lượng", "Duration"],
  speakers: ["Người nói", "Speakers"],
  actions: ["Thao tác", "Actions"],
  recordingWhen: ["ngày {date}, lúc {time}", "on {date} at {time}"],
  archiveWhen: ["Lưu trữ bản ghi {when}", "Archive recording {when}"],
  deleteWhen: ["Xóa bản ghi {when}", "Delete recording {when}"],
  openWhen: ["Mở bản ghi {when}", "Open recording {when}"],
  openRecording: ["Mở bản ghi", "Open recording"],
  loadingRecording: ["Đang tải bản ghi…", "Loading recording…"],
  rawAvailable: ["Bạn có thể nghe lại và xem lời thoại gốc.", "You can play the audio and view the raw transcript."],
  openError: ["Không thể mở bản ghi", "Could not open the recording"],
  expired: ["Bản ghi có thể đã hết hạn. Mở thư viện để xem các bản còn lưu.", "The recording may have expired. Open the library to see available recordings."],
  sessionReadError: ["Không thể đọc trạng thái phiên ghi.", "Could not read the recording session status."],
  settings: ["Cài đặt", "Settings"],
  uiLanguage: ["Ngôn ngữ giao diện", "Interface language"],
  settingsReadError: ["Không thể tải cài đặt.", "Could not load settings."],
  settingsSaveError: ["Không thể lưu ngôn ngữ giao diện.", "Could not save the interface language."],
  displaySettings: ["Hiển thị", "Display"],
  assistantSettings: ["Trợ lý AI", "AI assistant"],
  assistantConnection: ["Kết nối mô hình", "Model connection"],
  assistantProvider: ["Nhà cung cấp", "Provider"],
  assistantCompatible: ["API tương thích", "Compatible API"],
  assistantOllamaRefresh: ["Làm mới danh sách", "Refresh models"],
  assistantOllamaSelect: ["Chọn mô hình", "Select a model"],
  assistantOllamaLoading: ["Đang tìm mô hình Ollama…", "Finding Ollama models…"],
  assistantOllamaEmpty: ["Chưa có mô hình nào trong Ollama. Hãy tải một mô hình rồi làm mới danh sách.", "No models are installed in Ollama. Download a model and refresh the list."],
  assistantOllamaUnavailable: ["Không thể tải danh sách mô hình. Hãy mở Ollama trên máy chạy LaS rồi làm mới danh sách.", "Could not load models. Start Ollama on the computer running LaS and refresh the list."],
  assistantOllamaUnreachable: ["Không thể kết nối với Ollama. Hãy mở Ollama trên máy chạy LaS rồi thử lại.", "Could not reach Ollama. Start Ollama on the computer running LaS and try again."],
  assistantOllamaInvalidResponse: ["Ollama trả về danh sách mô hình không hợp lệ.", "Ollama returned an invalid model list."],
  assistantOllamaMissing: ["Mô hình đã chọn không còn trong danh sách. Hãy chọn một mô hình khác hoặc tải lại mô hình đó trong Ollama.", "The selected model is no longer listed. Choose another model or download it again in Ollama."],
  assistantOllamaModelUnavailable: ["Mô hình Ollama đã chọn không còn khả dụng. Hãy tải lại mô hình hoặc chọn mô hình khác trong Cài đặt → Trợ lý AI.", "The selected Ollama model is no longer available. Download it again or choose another model in Settings → AI assistant."],
  theme: ["Giao diện", "Theme"],
  light: ["Sáng", "Light"],
  dark: ["Tối", "Dark"],
  system: ["Theo hệ thống", "System"],
  themeSaveError: ["Không thể lưu giao diện.", "Could not save the theme."],
  apiBaseUrl: ["URL API", "API URL"],
  assistantModel: ["Mô hình", "Model"],
  assistantApiKey: ["Khóa API (tùy chọn)", "API key (optional)"],
  assistantKeySaved: ["Đã lưu khóa API. Nhập khóa mới để thay thế.", "An API key is saved. Enter a new key to replace it."],
  assistantClearKey: ["Xóa khóa đã lưu", "Remove saved key"],
  assistantAddProfile: ["Thêm trợ lý", "Add assistant"],
  assistantEditProfile: ["Sửa trợ lý", "Edit assistant"],
  assistantProfileName: ["Tên trợ lý", "Assistant name"],
  assistantProfileTask: ["Nhiệm vụ của trợ lý này", "This assistant’s task"],
  assistantSaveProfile: ["Lưu", "Save"],
  assistantProfileSaveError: ["Không thể lưu trợ lý. Hãy thử lại.", "Could not save the assistant. Try again."],
  assistantProfileInvalid: ["Nhập tên và nhiệm vụ hợp lệ cho trợ lý.", "Enter a valid name and task for the assistant."],
  assistantProfileUnavailable: ["Trợ lý đã chọn không còn khả dụng.", "The selected assistant is no longer available."],
  assistantDefaultProfile: ["Trợ lý mặc định", "Default assistant"],
  assistantChooseProfile: ["Chọn trợ lý", "Choose an assistant"],
  assistantAutoPause: ["Tự động phân tích khi tạm dừng", "Automatically analyze on pause"],
  assistantPrivacy: ["Khi phân tích, LaS gửi lời thoại đã nhận dạng đến API bạn cấu hình.", "When analyzing, LaS sends the transcript to your configured API."],
  assistantOllamaPrivacy: ["Khi phân tích, LaS gửi lời thoại đã nhận dạng đến Ollama trên cùng máy. Ollama cần đang chạy.", "When analyzing, LaS sends the transcript to Ollama on the same computer. Ollama must be running."],
  assistantSaved: ["Đã lưu cài đặt trợ lý.", "Assistant settings saved."],
  assistantSaveError: ["Không thể lưu cài đặt trợ lý. Hãy chọn Thử lưu lại.", "Could not save assistant settings. Select Retry save."],
  assistantRetrySave: ["Thử lưu lại", "Retry save"],
  assistantTest: ["Kiểm tra kết nối", "Test connection"],
  assistantTesting: ["Đang kiểm tra kết nối…", "Testing the connection…"],
  assistantTestPassed: ["Kết nối thành công.", "Connection successful."],
  assistantUnconfigured: ["Thiết lập mô hình trong Cài đặt → Trợ lý AI để phân tích lời thoại.", "Set up a model in Settings → AI assistant to analyze the transcript."],
  assistantEmptyTranscript: ["Phân tích sẽ khả dụng khi có lời thoại đã nhận dạng.", "Analysis is available once some speech has been transcribed."],
  assistantAnalyze: ["Phân tích", "Analyze"],
  assistantCloseAnalysis: ["Đóng phần phân tích", "Close analysis"],
  assistantAnalysisResult: ["Kết quả phân tích", "Analysis result"],
  assistantCopy: ["Sao chép", "Copy"],
  assistantCopied: ["Đã sao chép kết quả.", "Analysis copied."],
  assistantCopyError: ["Không thể sao chép kết quả.", "Could not copy the analysis."],
  assistantAnalyzing: ["Đang phân tích lời thoại…", "Analyzing the transcript…"],
  assistantStale: ["Có lời thoại mới. Kết quả sẽ cập nhật khi tạm dừng.", "New transcript text is available. The result will update when you pause."],
  assistantAnalysisError: ["Không thể phân tích lời thoại. Hãy thử lại.", "Could not analyze the transcript. Try again."],
  assistantTestError: ["Không thể kiểm tra kết nối. Hãy thử lại.", "Could not test the connection. Try again."],
  assistantInvalidEndpoint: ["Nhập URL gốc của API OpenAI-compatible hợp lệ.", "Enter a valid OpenAI-compatible API base URL."],
  assistantInvalidConfig: ["Kiểm tra URL API, mô hình và các cài đặt trợ lý.", "Check the API URL, model, and assistant settings."],
  assistantTooLong: ["Lời thoại vượt quá độ dài có thể phân tích.", "The transcript is too long to analyze."],
  assistantCredentialsError: ["Không thể truy cập khóa API đã lưu.", "Could not access the saved API key."],
  assistantUnreachable: ["Không thể kết nối với API. Kiểm tra URL rồi thử lại.", "Could not reach the API. Check the URL and try again."],
  assistantTimeout: ["API phản hồi quá chậm. Hãy thử lại.", "The API took too long to respond. Try again."],
  assistantUnauthorized: ["API từ chối xác thực. Kiểm tra khóa API.", "The API rejected authentication. Check your API key."],
  assistantRateLimited: ["API giới hạn số yêu cầu. Hãy thử lại sau.", "The API is rate limiting requests. Try again later."],
  assistantProviderError: ["API không xử lý được yêu cầu. Kiểm tra cấu hình rồi thử lại.", "The API could not process the request. Check your settings and try again."],
  assistantInvalidResponse: ["API trả về kết quả không hợp lệ. Kiểm tra cấu hình rồi thử lại.", "The API returned an invalid result. Check your settings and try again."],
  livePanels: ["Nội dung phiên ghi", "Recording content"],
  liveTabTranscript: ["Lời thoại", "Transcript"],
  unsupportedLanguage: ["Ngôn ngữ giao diện này chưa được hỗ trợ.", "This interface language is unsupported."],
  localOriginRequired: ["Hãy sử dụng ứng dụng LaS trên máy này.", "Use LaS on this computer."],
  unsupportedAsrLanguage: ["Ngôn ngữ nhận dạng này chưa được hỗ trợ.", "This recognition language is unsupported."],
  sessionNotFound: ["Phiên ghi không tồn tại hoặc đã hết hạn.", "The session was not found or has expired."],
  captureUnavailable: ["Không thể thu âm thanh hệ thống.", "System audio capture is unavailable."],
  captureFailed: ["Quá trình thu âm thanh bị gián đoạn.", "Audio capture stopped unexpectedly."],
  captureDeviceFailed: ["Không thể đọc âm thanh từ thiết bị phát mặc định.", "Could not capture audio from the default playback device."],
  microphoneUnavailable: ["Không tìm thấy micrô khả dụng. Kiểm tra thiết bị đầu vào mặc định và quyền truy cập micrô cho ứng dụng trên máy tính trong Cài đặt Windows.", "No microphone is available. Check the default input device and microphone access for desktop apps in Windows Settings."],
  microphoneDeviceFailed: ["Không thể thu âm từ micrô mặc định. Kiểm tra kết nối và quyền truy cập micrô cho ứng dụng trên máy tính trong Cài đặt Windows.", "Could not capture audio from the default microphone. Check its connection and microphone access for desktop apps in Windows Settings."],
  unsupportedAudioSource: ["Nguồn âm thanh này chưa được hỗ trợ.", "This audio source is unsupported."],
  captureOverrun: ["Nhận dạng giọng nói không theo kịp luồng âm thanh.", "Speech recognition could not keep up with the audio."],
  reviewNotEnabled: ["Phiên này không được lưu để xem lại.", "This session was started without review enabled."],
  sessionInactive: ["Phiên ghi đã kết thúc.", "The recording session has ended."],
  modelNotReady: ["Mô hình nhận dạng chưa sẵn sàng.", "The speech recognition model is unavailable."],
  modelSetupFailed: ["Không thể nạp mô hình nhận dạng.", "Could not load the speech recognition model."],
  sessionInProgress: ["Đang có một phiên ghi khác.", "Another recording is active."],
  recordingIoFailed: ["Không thể đọc hoặc ghi âm thanh.", "Could not read or write the recorded audio."],
  asrFailed: ["Quá trình nhận dạng giọng nói thất bại.", "Speech recognition failed."],
  wavSizeLimit: ["Bản ghi đã đạt kích thước WAV tối đa.", "The recording reached the maximum WAV size."],
  diarizationFailed: ["Không thể phân biệt người nói trong bản ghi.", "Could not identify speakers in the recording."],
  reviewSaveFailed: ["Không thể lưu bản ghi để xem lại.", "Could not save the recording for review."],
  invalidSpeakerName: ["Tên người nói không hợp lệ.", "Enter a valid speaker name."],
  speakerNotFound: ["Không tìm thấy người nói trong bản ghi.", "The speaker was not found in this recording."],
  recordingStorageError: ["Không thể truy cập bản ghi.", "Could not access the recordings."],
  recordingNotFound: ["Không tìm thấy bản ghi.", "The recording was not found."],
};
const errorMessages = {
  unsupported_ui_language: 'unsupportedLanguage',
  local_origin_required: 'localOriginRequired',
  unsupported_language: 'unsupportedAsrLanguage',
  session_not_found: 'sessionNotFound',
  capture_unavailable: 'captureUnavailable',
  capture_failed: 'captureFailed',
  capture_device_failed: 'captureDeviceFailed',
  microphone_unavailable: 'microphoneUnavailable',
  microphone_device_failed: 'microphoneDeviceFailed',
  unsupported_audio_source: 'unsupportedAudioSource',
  capture_overrun: 'captureOverrun',
  capture_closed: 'captureFailed',
  review_not_enabled: 'reviewNotEnabled',
  session_inactive: 'sessionInactive',
  not_ready: 'modelNotReady',
  model_setup_failed: 'modelSetupFailed',
  session_in_progress: 'sessionInProgress',
  recording_io_failed: 'recordingIoFailed',
  asr_failed: 'asrFailed',
  wav_size_limit: 'wavSizeLimit',
  diarization_failed: 'diarizationFailed',
  review_save_failed: 'reviewSaveFailed',
  invalid_speaker_name: 'invalidSpeakerName',
  speaker_not_found: 'speakerNotFound',
  recording_storage_error: 'recordingStorageError',
  recording_not_found: 'recordingNotFound',
  archive_failed: 'archiveError',
};
const assistantErrorMessages = {
  assistant_profile_invalid: 'assistantProfileInvalid',
  assistant_profile_not_found: 'assistantProfileUnavailable',
  assistant_not_configured: 'assistantUnconfigured',
  assistant_invalid_endpoint: 'assistantInvalidEndpoint',
  assistant_invalid_config: 'assistantInvalidConfig',
  assistant_empty_transcript: 'assistantEmptyTranscript',
  assistant_transcript_too_long: 'assistantTooLong',
  assistant_credentials_error: 'assistantCredentialsError',
  assistant_unreachable: 'assistantUnreachable',
  assistant_timeout: 'assistantTimeout',
  assistant_unauthorized: 'assistantUnauthorized',
  assistant_rate_limited: 'assistantRateLimited',
  assistant_provider_error: 'assistantProviderError',
  assistant_invalid_response: 'assistantInvalidResponse',
  ollama_unavailable: 'assistantOllamaUnreachable',
  ollama_invalid_response: 'assistantOllamaInvalidResponse',
  ollama_model_unavailable: 'assistantOllamaModelUnavailable',
};
let uiLanguage = 'vi';

function t(key, values) {
  const entries = messages[key];
  const text = entries[uiLanguage === 'en' ? 1 : 0] ?? entries[0];
  return values ? text.replace(/\{(\w+)\}/g, (_, name) => values[name]) : text;
}

const svg = {
  sparkle: '<path d="M11 3a10 10 0 0 0 8 8 10 10 0 0 0-8 8 10 10 0 0 0-8-8 10 10 0 0 0 8-8zm9 13v6m-3-3h6"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
  play: '<path d="M6 4.5a1 1 0 0 1 1.5-.8l12 7.5a1 1 0 0 1 0 1.6l-12 7.5a1 1 0 0 1-1.5-.8z" fill="currentColor" stroke="none"/>',
  pause: '<rect x="5" y="4" width="5" height="16" rx="1.5" fill="currentColor" stroke="none"/><rect x="14" y="4" width="5" height="16" rx="1.5" fill="currentColor" stroke="none"/>',
  stop: '<rect x="5" y="5" width="14" height="14" rx="2" fill="currentColor" stroke="none"/>',
  record: '<circle cx="12" cy="12" r="7" fill="currentColor" stroke="none"/>',
  plus: '<path d="M12 5v14 M5 12h14"/>',
  speaker: '<path d="M11 5 6 9H3v6h3l5 4z M15 9a4 4 0 0 1 0 6 M18 6a8 8 0 0 1 0 12"/>',
  microphone: '<rect x="9" y="3" width="6" height="12" rx="3"/><path d="M5 11v1a7 7 0 0 0 14 0v-1m-7 8v3m-3 0h6"/>',
  bothAudioSources: '<path d="M9 6 5 9H2v5h3l4 3z"/><rect x="15" y="4" width="4" height="9" rx="2"/><path d="M12 10v2a5 5 0 0 0 10 0v-2m-5 7v3m-2 0h4"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  mute: '<path d="M11 5 6 9H3v6h3l5 4z M16 9l6 6m0-6-6 6"/>',
  library: '<rect x="3" y="4" width="5" height="16" rx="1"/><rect x="8" y="4" width="5" height="16" rx="1"/><path d="m14 6 4-2 5 15-4 2z"/>',
  settings: '<path d="m9 4 1-2h4l1 2 2 1h2l2 3-1 2v4l1 2-2 3h-2l-2 1-1 2h-4l-1-2-2-1H5l-2-3 1-2v-4L3 8l2-3h2z"/><circle cx="12" cy="12" r="3"/>',
  display: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v4m-4 0h8"/>',
  archive: '<path d="M3 9h18l-2-5H5z M4 9v11h16V9 M9 13h6"/>',
  trash: '<path d="M3 6h18 M8 6V4h8v2 M5 6l1 14h12l1-14 M10 10v6 M14 10v6"/>',
  plug: '<path d="M9 3v5m6-5v5M7 8h10v3a5 5 0 0 1-10 0zm5 8v5"/>',
  save: '<path d="M5 3h12l4 4v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm2 0v6h10V3M7 21v-7h10v7"/>',
  spinner: '<path d="M12 3a9 9 0 1 1-9 9"/>',
  check: '<path d="m5 12 5 5 9-10"/>',
  edit: '<path d="m5 15-1 5 5-1L20 8l-4-4z M14 6l4 4"/>',
  back: '<path d="m15 5-7 7 7 7"/>',
  next: '<path d="m9 5 7 7-7 7"/>',
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 5 5"/>',
  file: '<path d="M7 3h7l5 5v13H5V3z M14 3v5h5 M8 14v3m3-5v7m3-6v5m3-4v3"/>',
};
const icon = name => `<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${svg[name]}</svg>`;
const escape = value => String(value ?? '').replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
const sessionPath = id => '/v1/sessions/' + encodeURIComponent(id);
const recordingPath = id => '/v1/recordings/' + encodeURIComponent(id);
const locales = { vi: 'vi-VN', en: 'en-US' };
const localDate = new Intl.DateTimeFormat(locales.vi, { day: '2-digit', month: '2-digit', year: 'numeric' });
const localTime = new Intl.DateTimeFormat(locales.vi, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const numberFormats = Object.fromEntries(Object.entries(locales).map(([language, locale]) =>
  [language, new Intl.NumberFormat(locale)]));
const audioSources = {
  system_audio: { label: 'systemAudio', glyph: 'speaker', description: 'systemAudioDescription', ready: 'readyHint', waiting: 'waitingAudio' },
  microphone: { label: 'microphone', glyph: 'microphone', description: 'microphoneDescription', ready: 'microphoneReadyHint', waiting: 'waitingMicrophone' },
  both: { label: 'bothAudioSources', glyph: 'bothAudioSources', description: 'bothAudioSourcesDescription', ready: 'bothAudioSourcesReadyHint', waiting: 'waitingBothAudioSources' },
};

let health = { status: 'loading' };
let view = '';
let capture = null;
let captureBusy = false;
let selectedAudioSource = 'system_audio';
let liveRows = new Map();
let raw = false;
let detail = null;
let reviewRowsBySegment = [];
let highlighted = null;
let seekPending = null;
let reviewAnalysisRequest;
let reviewBeforeSettings = null;
let ready = false;
let archivedOnly = false;
let archiveCount = null;
let libraryQuery = '';
let libraryTimer = 0;
let libraryRequest;
const pendingLibraryArchives = new Set();
const pendingReviewArchives = new Set();
const pendingRecordingDeletes = new Set();
let languageBusy = false;
let themeBusy = false;
let uiTheme = 'system';
const themes = ['light', 'dark', 'system'];
const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
const narrowAnalysis = window.matchMedia('(max-width: 700px)');
let assistantSettings = { provider: 'compatible', base_url: '', model: '', instructions: '', auto_on_pause: false, has_api_key: false };
let assistantProfiles = [];
const assistantSaveQueue = [];
let assistantSaveRunning = false;
let assistantSaveActive;
let assistantSaveFailed;
let settingsReadError;
let settingsTab = 'display';
let tooltipAnchor = null;
let routeVersion = 0;
let renameTarget;
let deleteTarget;

function clock(ms) {
  const total = Math.max(0, Math.floor(Number(ms || 0) / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = String(Math.floor(total / 60) % 60).padStart(2, '0');
  const seconds = String(total % 60).padStart(2, '0');
  return hours ? `${hours}:${minutes}:${seconds}` : `${minutes}:${seconds}`;
}

async function request(path, method = 'GET', body, signal) {
  const options = { method, signal, cache: 'no-store' };
  if (body !== undefined) {
    options.headers = { 'Content-Type': 'application/json' };
    options.body = JSON.stringify(body);
  }
  const response = await fetch(path, options);
  if (response.status === 204) return { status: 204, data: null };
  const result = await response.json().catch(() => null);
  if (!response.ok) {
    const error = new Error(result?.error?.message || `HTTP ${response.status}`);
    error.status = response.status;
    error.code = result?.error?.code;
    throw error;
  }
  return { status: response.status, data: result };
}

function notify(message = '') {
  $('message').hidden = !message;
  $('message').textContent = message;
}

function describe(error) {
  if (error instanceof TypeError) return t('connectionError');
  return Object.hasOwn(errorMessages, error.code) ? t(errorMessages[error.code]) : error.message;
}

function tooltipAttributes(key, label = t(key)) {
  return `aria-label="${escape(label)}" data-tooltip="${escape(t(key))}"`;
}

function hideTooltip() {
  tooltipAnchor = null;
  tooltip.hidden = true;
}

function positionTooltip() {
  if (!tooltipAnchor?.isConnected) {
    hideTooltip();
    return;
  }
  const anchor = tooltipAnchor.getBoundingClientRect();
  const { offsetWidth: width, offsetHeight: height } = tooltip;
  const gap = 8;
  const viewportWidth = document.documentElement.clientWidth;
  const viewportHeight = document.documentElement.clientHeight;
  const left = Math.max(gap, Math.min(anchor.left + (anchor.width - width) / 2, viewportWidth - width - gap));
  const below = anchor.bottom + gap;
  const top = Math.max(gap, Math.min(below + height + gap <= viewportHeight ? below : anchor.top - height - gap,
    viewportHeight - height - gap));
  tooltip.style.left = `${left}px`;
  tooltip.style.top = `${top}px`;
}

function showTooltip(anchor) {
  if (!anchor?.dataset.tooltip) return;
  tooltipAnchor = anchor;
  tooltip.textContent = anchor.dataset.tooltip;
  tooltip.hidden = false;
  positionTooltip();
}

function setIconAction(button, label, glyph) {
  if (button.dataset.tooltip === label && button.dataset.icon === glyph) return;
  button.dataset.tooltip = label;
  button.dataset.icon = glyph;
  button.setAttribute('aria-label', label);
  button.innerHTML = icon(glyph);
  if (tooltipAnchor === button) showTooltip(button);
}

function setView(name, controls, contents) {
  hideTooltip();
  reviewAnalysisRequest?.abort();
  reviewAnalysisRequest = undefined;
  view = name;
  document.title = name === 'ready' || name === 'live' ? 'LaS' : `${t(name === 'loading' || name === 'review' ? 'transcript' : name)} · LaS`;
  toolbar.className = 'toolbar frame ' + name;
  toolbar.innerHTML = controls;
  main.innerHTML = contents;
}

function empty(title, body = '', retry = false) {
  return `<div class="empty"><strong>${escape(title)}</strong>${body ? `<p>${escape(body)}</p>` : ''}${retry ? `<button id="retry" type="button">${t('retry')}</button>` : ''}</div>`;
}

function openLibrary() {
  navigate('#thu-vien');
}

async function openNewRecording() {
  await navigate('');
  const control = $('start') || $('capture-toggle');
  if (view === 'ready' || view === 'live') (control && !control.disabled ? control : main).focus();
}

function navigate(hash, replace = false) {
  if (location.hash !== hash) {
    history[replace ? 'replaceState' : 'pushState'](null, '', hash || location.pathname);
  }
  return route();
}

function sourceSelector() {
  return `<button id="audio-source" type="button" popovertarget="audio-source-menu" aria-haspopup="menu" aria-expanded="false"></button>
    <div id="audio-source-menu" popover role="menu" aria-label="${t('audioSource')}">
      ${Object.entries(audioSources).map(([value, { label, glyph, description }]) => `
        <button type="button" role="menuitemradio" tabindex="-1" data-source="${value}"
          aria-labelledby="source-${value}-name" aria-describedby="source-${value}-description">
          ${icon(glyph)}
          <span><span id="source-${value}-name">${t(label)}</span>
            <small id="source-${value}-description">${t(description)}</small></span>
          ${icon('check')}
        </button>`).join('')}
    </div>`;
}

function positionSourceMenu() {
  const menu = $('audio-source-menu');
  if (!menu?.matches(':popover-open')) return;
  const anchor = $('audio-source').getBoundingClientRect();
  const right = document.documentElement.clientWidth - menu.offsetWidth - 8;
  menu.style.left = `${Math.max(8, Math.min(anchor.left, right))}px`;
  menu.style.top = `${anchor.bottom + 8}px`;
}

function bindSourceSelector() {
  const trigger = $('audio-source');
  const menu = $('audio-source-menu');
  const options = Array.from(menu.querySelectorAll('[data-source]'));
  let openingOption;
  const close = () => {
    menu.hidePopover();
    trigger.focus({ preventScroll: true });
  };

  const updateSelection = () => {
    const { label, glyph } = audioSources[selectedAudioSource];
    trigger.innerHTML = `${icon(glyph)} ${t(label)} ${icon('down')}`;
    trigger.setAttribute('aria-label', t('currentAudioSource', { source: t(label) }));
    for (const option of options) {
      option.setAttribute('aria-checked', String(option.dataset.source === selectedAudioSource));
    }
  };

  trigger.addEventListener('keydown', event => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      openingOption = event.key === 'ArrowDown' ? options[0] : options.at(-1);
      menu.showPopover({ source: trigger });
    }
  });
  menu.addEventListener('toggle', () => {
    const open = menu.matches(':popover-open');
    trigger.setAttribute('aria-expanded', String(open));
    if (open) {
      positionSourceMenu();
      (openingOption ?? menu.querySelector('[aria-checked="true"]')).focus({ preventScroll: true });
    }
    openingOption = undefined;
  });
  menu.addEventListener('keydown', event => {
    if (event.key === 'Escape' || event.key === 'Tab') {
      if (event.key === 'Escape') event.preventDefault();
      close();
      return;
    }
    const index = options.indexOf(document.activeElement);
    let next;
    switch (event.key) {
      case 'ArrowDown': next = (index + 1) % options.length; break;
      case 'ArrowUp': next = (index + options.length - 1) % options.length; break;
      case 'Home': next = 0; break;
      case 'End': next = options.length - 1; break;
      default: return;
    }
    event.preventDefault();
    options[next].focus();
  });
  for (const option of options) {
    option.onclick = () => {
      if (captureBusy) return;
      if (selectedAudioSource !== option.dataset.source) {
        selectedAudioSource = option.dataset.source;
        updateSelection();
        notify();
        updateReady();
      }
      close();
    };
  }
  updateSelection();
}

function libraryButton({ iconOnly = false } = {}) {
  if (iconOnly) return `<button id="library-button" type="button" class="square quiet" ${tooltipAttributes('library')}>${icon('library')}</button>`;
  return `<button id="library-button" type="button" class="quiet">${icon('library')} ${t('library')}</button>`;
}

function settingsButton({ iconOnly = false } = {}) {
  if (iconOnly) return `<button id="settings-button" type="button" class="square quiet" ${tooltipAttributes('settings')}>${icon('settings')}</button>`;
  return `<button id="settings-button" type="button" class="quiet">${icon('settings')} ${t('settings')}</button>`;
}

async function openSettings() {
  history.pushState({ fromToolbar: true }, '', '#cai-dat');
  await route();
  if (view === 'settings') $('settings-heading').focus();
}

function backButton() {
  return `<button id="back" class="square quiet" type="button" ${tooltipAttributes('back')}>${icon('back')}</button>`;
}

function newRecordingButton() {
  return `<button id="new-recording" class="primary" type="button">${icon('plus')}<span>${t('newRecording')}</span></button>`;
}

function renderReady() {
  setView('ready', `<button id="start" type="button" class="primary">${icon('record')}<span>${t('start')}</span></button>
    ${sourceSelector()}<span class="spacer"></span><div class="ready-navigation">${libraryButton()} ${settingsButton()}</div>`,
  `<div class="section-head"><h1>${t('liveTranscript')}</h1></div><div id="ready-state" role="status"></div>`);
  $('library-button').onclick = openLibrary;
  $('settings-button').onclick = openSettings;
  $('start').onclick = startCapture;
  bindSourceSelector();
  updateReady();
}

function applyLanguage(language) {
  uiLanguage = language;
  document.documentElement.lang = language;
  document.querySelector('.skip').textContent = t('skip');
  toolbar.setAttribute('aria-label', t('controls'));
  $('rename-heading').textContent = t('renameSpeaker');
  $('rename-label').textContent = t('displayName');
  $('cancel-name').textContent = t('cancel');
  $('save-name').textContent = t('saveName');
}

function readLanguage(data) {
  if (!Object.hasOwn(locales, data?.ui_language)) throw new Error();
  return data.ui_language;
}

async function loadSettings() {
  try {
    const { data } = await request('/v1/settings');
    applyLanguage(readLanguage(data));
    uiTheme = themes.includes(data.ui_theme) ? data.ui_theme : 'system';
    applyTheme();
    assistantSettings = { ...assistantSettings, ...data.assistant };
    assistantProfiles = data.assistant_profiles ?? [];
    settingsReadError = false;
  } catch {
    settingsReadError = true;
  }
}


function updateLanguageOptions() {
  for (const input of main.querySelectorAll('[name="ui-language"]')) {
    input.checked = input.value === uiLanguage;
    input.setAttribute('aria-disabled', String(languageBusy));
  }
}

function showSettingsError(text = '') {
  $('settings-error').textContent = text;
  $('settings-error').hidden = !text;
}

async function saveLanguage(language) {
  updateLanguageOptions();
  if (languageBusy || language === uiLanguage) return;
  languageBusy = true;
  updateLanguageOptions();
  showSettingsError();
  try {
    const { data } = await request('/v1/settings/ui-language', 'PUT', { ui_language: language });
    applyLanguage(readLanguage(data));
    settingsReadError = false;
    if (view === 'settings') {
      renderSettings();
      main.querySelector('[name="ui-language"]:checked').focus();
    } else if (view === 'review') {
      const settingsFocused = document.activeElement === $('settings-button');
      renderReview({ keepAudio: true });
      if (settingsFocused) $('settings-button').focus({ preventScroll: true });
    } else {
      route();
    }
  } catch (error) {
    if (view === 'settings') {
      showSettingsError(error.code === 'unsupported_ui_language' ? describe(error) : t('settingsSaveError'));
    }
  } finally {
    languageBusy = false;
    updateLanguageOptions();
  }
}

function updateReady() {
  if (view !== 'ready') return;
  const allowed = ready && health.status === 'ready';
  $('start').disabled = !allowed || captureBusy;
  $('audio-source').disabled = captureBusy;
  if (!ready) {
    $('ready-state').innerHTML = empty(t('connecting'));
  } else if (health.status === 'loading') {
    $('ready-state').innerHTML = empty(t('loadingModel'), t('whileLoading'));
  } else if (health.status !== 'ready') {
    $('ready-state').innerHTML = empty(t('cantStart'), health.error ? describe(health.error) : t('checkApp'), true);
    $('retry').onclick = checkHealth;
  } else {
    $('ready-state').innerHTML = empty(t('ready'), t(audioSources[selectedAudioSource].ready));
  }
}

let healthTimer;
async function checkHealth() {
  clearTimeout(healthTimer);
  try {
    const response = await fetch('/healthz', { cache: 'no-store' });
    health = await response.json();
  } catch (error) {
    health = { status: 'unavailable', error };
  }
  updateReady();
  if (health.status !== 'ready') healthTimer = setTimeout(checkHealth, 3000);
}

async function startCapture() {
  if (captureBusy) return;
  notify();
  stopPlayer();
  captureBusy = true;
  if ($('audio-source-menu').matches(':popover-open')) $('audio-source-menu').hidePopover();
  updateReady();
  try {
    const { data } = await request('/v1/sessions', 'POST', {
      language: 'vi-VN', keep_for_review: true, audio_source: selectedAudioSource,
    });
    setCapture(data);
    await navigate(`#phien/${data.id}`);
  } catch (error) {
    try {
      const { data } = await request('/v1/sessions/active');
      if (data) {
        setCapture(data);
        await navigate(`#phien/${data.id}`);
        return;
      }
    } catch { /* The original error explains the failed start. */ }
    notify(t('startError') + ' ' + describe(error));
    checkHealth();
  } finally {
    captureBusy = false;
    updateReady();
    updateCaptureControls();
  }
}

function setCapture(snapshot) {
  if (capture?.id !== snapshot.id) {
    closeStream(capture);
    capture = {
      id: snapshot.id, state: 'recording', duration_ms: 0, audio_source: 'system_audio',
      waveform: [], lines: new Map(), cursor: 0, disconnected: false,
    };
  }
  mergeCapture(capture, snapshot);
}

function mergeCapture(session, snapshot, sequence = 0) {
  if (sequence && sequence <= session.cursor) return;
  if (sequence) session.cursor = sequence;
  session.state = snapshot.state ?? session.state;
  if (Object.hasOwn(audioSources, snapshot.audio_source)) session.audio_source = snapshot.audio_source;
  session.duration_ms = Math.max(session.duration_ms, snapshot.duration_ms ?? 0);
  if (Number.isFinite(snapshot.peak) && session.state === 'recording') {
    session.waveform.push(Math.max(0, Math.min(snapshot.peak, 1)));
    if (session.waveform.length > 160) session.waveform.shift();
  }
  if (session === capture) updateCaptureControls();
}

function renderLive() {
  setView('live', `<button id="capture-toggle" class="transport dark" type="button"></button>
    <span id="capture-state" class="capture-state"><span class="dot"></span><span id="capture-label" role="status"></span></span>
    <span id="capture-clock" class="clock" aria-label="${t('recordedDuration')}"></span>
    <div class="wave" aria-hidden="true"><canvas id="wave"></canvas></div>
    <span class="divider"></span>
    <button id="live-analyze" class="square quiet" type="button" ${tooltipAttributes('assistantAnalyze')}>${icon('sparkle')}</button>
    <button id="finish" type="button" class="dark">${icon('stop')} ${t('finish')}</button>`,
  `<div id="live-workspace" class="analysis-workspace" data-tab="transcript">
    <div id="live-tabs" class="tabs" role="tablist" aria-label="${t('livePanels')}" hidden>
      <button id="live-tab-transcript" type="button" role="tab" data-tab="transcript" aria-controls="live-panel-transcript">${t('liveTabTranscript')}</button>
      <button id="live-tab-analysis" type="button" role="tab" data-tab="analysis" aria-controls="live-panel-assistant">${t('assistantAnalyze')}</button>
    </div>
    <div class="analysis-panes">
      <section id="live-panel-transcript" aria-labelledby="live-heading">
        <div class="section-head"><h1 id="live-heading">${t('liveTranscript')}</h1><span id="live-source" class="live-source"></span></div>
        <div id="live-empty" class="empty"><strong></strong></div><div id="live-lines"></div>
      </section>
      ${analysisDivider('live-divider', 'live-heading', 'live-panel-transcript')}
      <section id="live-panel-assistant" class="analysis-panel" aria-label="${t('assistantAnalysisResult')}" hidden>
        <button id="assistant-copy" class="analysis-panel-action square quiet" type="button" ${tooltipAttributes('assistantCopy')} hidden>${icon('copy')}</button>
        <p id="assistant-status" class="assistant-status" role="status"></p>
        ${analysisSkeleton()}
        <div id="assistant-result" class="assistant-result" hidden></div>
      </section>
    </div>
  </div>`);
  liveRows = new Map();
  $('capture-toggle').onclick = () => updateCapture('capture-state', { state: capture.state === 'paused' ? 'recording' : 'paused' });
  $('finish').onclick = finishCapture;
  for (const line of capture.lines.values()) drawLiveLine(line, false);
  mountAssistant();
  updateCaptureControls();
}

function updateCaptureControls() {
  if (view !== 'live' || !capture) return;
  const { state, duration_ms: duration, waveform, audio_source: source } = capture;
  const paused = state === 'paused';
  const finalizing = state === 'finalizing' || state === 'complete' || state === 'failed';
  const label = finalizing ? t('finalizing') : paused ? t('paused') : t('recording');
  const action = paused ? t('resume') : t('pause');
  const toggle = $('capture-toggle');
  setIconAction(toggle, action, paused ? 'play' : 'pause');
  $('capture-state').className = 'capture-state ' + state;
  if ($('capture-label').textContent !== label) $('capture-label').textContent = label;
  $('capture-clock').textContent = clock(duration);
  for (const control of [toggle, $('finish')]) control.disabled = finalizing || captureBusy;
  $('live-analyze').disabled = finalizing && !assistantState().open;
  const { label: sourceLabel, glyph, waiting } = audioSources[source];
  const liveSource = $('live-source');
  if (liveSource.dataset.source !== source) {
    liveSource.dataset.source = source;
    liveSource.innerHTML = `${icon(glyph)} ${t(sourceLabel)}`;
  }
  if (!liveRows.size) {
    const placeholder = $('live-empty').firstElementChild;
    const text = t(finalizing ? 'finalizingWait' : waiting);
    if (placeholder.textContent !== text) placeholder.textContent = text;
  }
  drawWave($('wave'), waveform);
}

function nearBottom(scroller) {
  return scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop < 80;
}

function drawLiveLine(line, follow = true) {
  const key = String(line.utterance_id);
  let row = liveRows.get(key);
  const transcriptPanel = $('live-panel-transcript');
  const scroller = !narrowAnalysis.matches && assistantState().open ? transcriptPanel : document.scrollingElement;
  const atBottom = follow && !transcriptPanel.hidden && nearBottom(scroller);
  if (!row) {
    row = document.createElement('div');
    row.innerHTML = '<span class="time"></span><p></p>';
    liveRows.set(key, row);
    $('live-lines').append(row);
    $('live-empty').hidden = true;
  }
  row.className = line.committed ? 'live-line' : 'live-line partial';
  row.firstElementChild.textContent = clock(line.start_ms ?? line.audio_ms);
  row.lastElementChild.textContent = line.text;
  updateAssistant();
  if (atBottom) scroller.scrollTop = scroller.scrollHeight;
}

function receiveLine(session, kind, payload) {
  const key = String(payload.utterance_id);
  if (session.lines.get(key)?.committed) return;
  const line = { ...payload, committed: kind === 'utterance' };
  session.lines.set(key, line);
  if (view === 'live' && capture === session) {
    drawLiveLine(line);
    const ai = assistantState(session);
    if (line.committed && ai.waitingForTranscript) analyzeTranscript();
  }
}

function closeStream(session) {
  session?.stream?.close();
  if (session) {
    session.stream = null;
    clearTimeout(session.recovery);
  }
}

function connect(session) {
  closeStream(session);
  const stream = new EventSource(sessionPath(session.id) + '/events');
  session.stream = stream;
  stream.onopen = () => {
    if (session.disconnected && capture === session && view === 'live') notify();
    session.disconnected = false;
    clearTimeout(session.recovery);
  };
  function event(kind, message) {
    if (session !== capture || session.stream !== stream) return;
    const sequence = Number(message.lastEventId) || 0;
    if (sequence && sequence <= session.cursor) return;
    const data = JSON.parse(message.data);
    if (kind === 'capture_status') {
      mergeCapture(session, data, sequence);
      return;
    }
    if (sequence) session.cursor = sequence;
    if (kind === 'partial' || kind === 'utterance') receiveLine(session, kind, data);
    if (kind === 'finalizing') mergeCapture(session, { state: 'finalizing' });
    if (kind === 'archive_error') session.archiveError = data;
    if (kind === 'final' || kind === 'error') completeCapture(session, kind === 'error' ? data : null);
  }
  for (const kind of ['capture_status', 'partial', 'utterance', 'finalizing', 'archive_error', 'final']) {
    stream.addEventListener(kind, message => event(kind, message));
  }
  stream.addEventListener('error', message => {
    if (message instanceof MessageEvent) {
      event('error', message);
      return;
    }
    if (session !== capture || session.stream !== stream) return;
    session.disconnected = true;
    if (view === 'live') notify(t('streamDisconnected'));
    clearTimeout(session.recovery);
    session.recovery = setTimeout(() => recoverCapture(session), 1000);
  });
}

async function updateCapture(action, body) {
  if (!capture || captureBusy) return;
  const session = capture;
  captureBusy = true;
  updateCaptureControls();
  notify();
  try {
    const { data } = await request(sessionPath(session.id) + '/' + action, 'PUT', body);
    if (capture === session && !session.terminal) {
      mergeCapture(session, data);
      if (body.state === 'paused' && data.state === 'paused') {
        const ai = assistantState(session);
        if (ai.enabled ?? assistantSettings.auto_on_pause) analyzeTranscript();
      }
    }
  } catch (error) {
    if (capture === session && !session.terminal) {
      notify(t('captureUpdateError') + ' ' + describe(error));
      await recoverCapture(session);
    }
  } finally {
    captureBusy = false;
    updateCaptureControls();
  }
}

async function finishCapture() {
  if (!capture || captureBusy) return;
  const session = capture;
  captureBusy = true;
  updateCaptureControls();
  notify();
  try {
    const { data } = await request(sessionPath(session.id) + '/stop', 'POST');
    if (capture !== session || session.terminal) return;
    if (data.state === 'complete' || data.state === 'failed') await recoverCapture(session);
    else mergeCapture(session, data);
  } catch (error) {
    if (capture === session && !session.terminal) {
      notify(t('captureFinishError') + ' ' + describe(error));
      await recoverCapture(session);
    }
  } finally {
    captureBusy = false;
    updateCaptureControls();
  }
}

async function recoverCapture(session) {
  if (session !== capture || session.terminal) return;
  try {
    const { status, data } = await request(sessionPath(session.id) + '/result');
    if (session !== capture || session.terminal) return;
    if (status === 200) {
      completeCapture(session);
      return;
    }
    const active = await request('/v1/sessions/active');
    if (session !== capture || session.terminal) return;
    if (active.data?.id === session.id) mergeCapture(session, active.data);
    else mergeCapture(session, data);
    if (session.stream?.readyState === EventSource.CLOSED) connect(session);
  } catch (error) {
    if (session !== capture || session.terminal) return;
    if (error.status === 404 || error.status >= 500) completeCapture(session, error);
    else if (session.disconnected) session.recovery = setTimeout(() => recoverCapture(session), 1600);
  }
}

function completeCapture(session, failure) {
  if (capture !== session || session.terminal) return;
  session.terminal = true;
  session.ai?.request?.abort();
  closeStream(session);
  if (view === 'live') {
    navigate(`#ban-ghi/${session.id}`, true).then(() => {
      if (detail?.id === session.id && session.archiveError) notify(describe(session.archiveError));
      if (failure && (detail?.id === session.id || location.hash === `#ban-ghi/${session.id}`)) {
        notify(t('finalizeError') + ' ' + describe(failure) + (detail?.id === session.id && raw ? ' ' + t('rawAvailable') : ''));
      }
    });
  }
}

function drawWave(canvas, peaks) {
  if (!canvas) return;
  const { width, height } = canvas.getBoundingClientRect();
  if (!width || !height) return;
  const dpr = window.devicePixelRatio || 1;
  const pixels = Math.round(width * dpr);
  const rows = Math.round(height * dpr);
  if (canvas.width !== pixels || canvas.height !== rows) {
    canvas.width = pixels;
    canvas.height = rows;
  }
  const context = canvas.getContext('2d');
  context.setTransform(dpr, 0, 0, dpr, 0, 0);
  context.clearRect(0, 0, width, height);
  const count = Math.max(1, Math.floor(width / 5));
  const step = width / count;
  context.lineWidth = Math.min(3, step * .6);
  context.lineCap = 'round';
  context.strokeStyle = '#00997c';
  for (let index = 0; index < count; index++) {
    const peak = peaks[peaks.length - count + index] ?? 0;
    const x = (index + .5) * step;
    const amplitude = 1 + Math.min(1, Math.max(0, Number(peak) || 0)) * (height / 2 - 7);
    context.beginPath();
    context.moveTo(x, height / 2 - amplitude);
    context.lineTo(x, height / 2 + amplitude);
    context.stroke();
  }
}

function stopPlayer() {
  if (audio.hasAttribute('src')) {
    audio.pause();
    audio.removeAttribute('src');
    audio.load();
  }
  seekPending = null;
}

function renderReview({ keepAudio = false } = {}) {
  setView('review', `${newRecordingButton()}
    <button id="play" class="transport dark" type="button"></button>
    <span id="play-clock" class="clock" aria-label="${t('playPosition')}"></span>
    <input id="seek" type="range" min="0" max="0" value="0" step="100" aria-label="${t('seek')}">
    <span class="divider"></span>
    <select class="rate" id="rate" aria-label="${t('rate')}">
      ${[.5, .75, 1, 1.25, 1.5, 2].map(rate => `<option value="${rate}">${numberFormats[uiLanguage].format(rate)}×</option>`).join('')}
    </select>
    <div class="review-actions">
      <div id="volume" class="volume"><button id="volume-toggle" class="square quiet" type="button" ${tooltipAttributes('volume')} aria-expanded="false" aria-controls="volume-slider">${icon('speaker')}</button>
      <div id="volume-slider" class="volume-slider" hidden><input type="range" min="0" max="100" value="100" aria-label="${t('volumeLevel')}" id="volume-value"></div></div>
      <button id="archive-recording" class="square" type="button"></button>
      <button id="review-analyze" class="square quiet" type="button" ${tooltipAttributes('assistantAnalyze')}>${icon('sparkle')}</button>
    </div>
    <span class="divider"></span><div class="review-navigation">${libraryButton({ iconOnly: true })} ${settingsButton({ iconOnly: true })}</div>`,
  `<div id="review-workspace" class="analysis-workspace" data-tab="transcript">
    <div id="review-tabs" class="tabs" role="tablist" aria-label="${t('livePanels')}" hidden>
      <button id="review-tab-transcript" type="button" role="tab" data-tab="transcript" aria-controls="review-transcript">${t('transcript')}</button>
      <button id="review-tab-analysis" type="button" role="tab" data-tab="analysis" aria-controls="review-analysis">${t('assistantAnalyze')}</button>
    </div>
    <div class="analysis-panes">
      <section id="review-transcript" aria-labelledby="review-heading">
        <div class="section-head"><div><h1 id="review-heading"></h1><p id="recording-meta" class="recording-meta"></p></div>
          <button id="raw-toggle" type="button"></button></div>
        <div id="review-lines"></div>
      </section>
      ${analysisDivider('review-divider', 'review-heading', 'review-transcript')}
      <section id="review-analysis" class="analysis-panel" aria-label="${t('assistantAnalysisResult')}" hidden>
        <button id="close-review-analysis" class="analysis-panel-action square quiet" type="button" ${tooltipAttributes('assistantCloseAnalysis')}>${icon('close')}</button>
        <p id="review-analysis-status" class="assistant-status" role="status"></p>
        ${analysisSkeleton()}
        <div id="review-analysis-result" class="assistant-result" hidden></div>
      </section>
    </div>
  </div>`);
  $('new-recording').onclick = openNewRecording;
  $('play').onclick = () => audio.paused ? playAudio() : audio.pause();
  $('review-lines').addEventListener('click', reviewClick);
  $('library-button').onclick = openLibrary;
  $('settings-button').onclick = openSettings;
  $('archive-recording').onclick = () => {
    if (detail.archived) openDeleteRecording(detail.id);
    else archiveRecording();
  };
  mountReviewAnalysis();
  $('raw-toggle').onclick = () => {
    raw = !raw;
    renderReviewContent();
  };
  $('seek').oninput = event => seek(Number(event.target.value));
  $('rate').value = String(audio.playbackRate);
  $('rate').onchange = event => { audio.playbackRate = Number(event.target.value); };
  $('volume-value').value = String(Math.round(audio.volume * 100));
  $('volume-value').oninput = event => {
    audio.muted = false;
    audio.volume = Number(event.target.value) / 100;
  };
  $('volume-toggle').onclick = () => showVolume($('volume-slider').hidden);
  $('volume').addEventListener('keydown', event => {
    if (event.key === 'Escape') {
      showVolume(false);
      $('volume-toggle').focus();
    }
  });
  renderReviewContent();
  if (!keepAudio) audio.src = recordingPath(detail.id) + '/audio';
  updatePlayer();
}

function showVolume(open) {
  $('volume-slider').hidden = !open;
  $('volume-toggle').setAttribute('aria-expanded', String(open));
  if (open) {
    hideTooltip();
    fitVolumeSlider();
    $('volume-value').focus();
  }
}

function fitVolumeSlider() {
  const slider = $('volume-slider');
  if (!slider || slider.hidden) return;
  const volume = $('volume').getBoundingClientRect();
  slider.style.marginRight = `${Math.min(0, volume.right - slider.offsetWidth - 8)}px`;
}

function speakerName(speakerId, alias = detail?.speaker_aliases?.[speakerId]) {
  if (!speakerId) return t('unknownSpeaker');
  const number = /^SPEAKER_(\d+)$/i.exec(speakerId);
  return alias || (number ? t('unnamedSpeaker', { number: Number(number[1]) }) : speakerId);
}

function reviewTranscriptSnapshot() {
  const format = segments => (segments ?? []).flatMap(segment => {
    const text = segment.text?.trim();
    if (!text) return [];
    const stamp = Number.isFinite(segment.start_ms) ? `[${clock(segment.start_ms)}] ` : '';
    const speaker = segment.speaker_id ? `${speakerName(segment.speaker_id)}: ` : '';
    return [stamp + speaker + text];
  }).join('\n');
  return format(detail.segments) || format(detail.raw_utterances);
}

function analysisDivider(id, headingId, transcriptId) {
  return `<div id="${id}" class="analysis-divider" role="separator" tabindex="0" aria-orientation="vertical"
    aria-labelledby="${headingId}" aria-controls="${transcriptId}"
    aria-valuemin="38" aria-valuemax="66" aria-valuenow="60" hidden></div>`;
}

function analysisSkeleton() {
  return `<div class="analysis-skeleton" aria-hidden="true">
    <div><i></i><i></i><i></i><i></i></div>
    <div><i></i><i></i><i></i></div>
  </div>`;
}

function mountReviewAnalysis() {
  const button = $('review-analyze');
  const workspace = $('review-workspace');
  const transcriptPanel = $('review-transcript');
  const closeButton = $('close-review-analysis');
  const analysisPanel = $('review-analysis');
  const status = $('review-analysis-status');
  const result = $('review-analysis-result');

  const close = () => {
    const transcriptScroll = narrowAnalysis.matches ? 0 : transcriptPanel.scrollTop;
    reviewAnalysisRequest?.abort();
    reviewAnalysisRequest = undefined;
    analysisPanel.removeAttribute('data-analysis-loading');
    workspace.removeAttribute('data-analysis-open');
    workspace.dataset.tab = 'transcript';
    button.removeAttribute('aria-disabled');
    updateReviewTabs();
    window.scrollTo(0, transcriptScroll);
    button.focus({ preventScroll: true });
  };
  closeButton.onclick = close;
  bindAnalysisDivider(workspace, $('review-divider'));
  bindTabs($('review-tabs'), name => {
    workspace.dataset.tab = name;
    updateReviewTabs();
  });
  for (const control of [workspace, button]) {
    control.addEventListener('keydown', event => {
      if (event.key === 'Escape' && workspace.hasAttribute('data-analysis-open')) {
        event.preventDefault();
        close();
      }
    });
  }

  const analyze = async profileId => {
    const wasClosed = !workspace.hasAttribute('data-analysis-open');
    const transcriptScroll = window.scrollY;
    workspace.setAttribute('data-analysis-open', '');
    workspace.dataset.tab = 'analysis';
    updateReviewTabs();
    if (narrowAnalysis.matches) window.scrollTo(0, 0);
    else if (wasClosed) transcriptPanel.scrollTop = transcriptScroll;
    if (reviewAnalysisRequest) return;
    result.hidden = true;
    renderAssistantResult(result, '');
    const transcript = reviewTranscriptSnapshot();
    if (!transcript || !assistantConfigured()) {
      status.textContent = t(transcript ? 'assistantUnconfigured' : 'assistantEmptyTranscript');
      return;
    }
    const controller = new AbortController();
    reviewAnalysisRequest = controller;
    button.setAttribute('aria-disabled', 'true');
    analysisPanel.setAttribute('data-analysis-loading', '');
    status.textContent = t('assistantAnalyzing');
    try {
      const text = await requestAnalysis(transcript, profileId, controller.signal);
      if (reviewAnalysisRequest !== controller) return;
      status.textContent = '';
      renderAssistantResult(result, text);
      result.hidden = false;
    } catch (error) {
      if (reviewAnalysisRequest === controller) status.textContent = assistantError(error, 'assistantAnalysisError');
    } finally {
      if (reviewAnalysisRequest === controller) {
        reviewAnalysisRequest = undefined;
        analysisPanel.removeAttribute('data-analysis-loading');
        button.removeAttribute('aria-disabled');
      }
    }
  };
  bindAssistantPicker(button, analyze, { hasTranscript: () => Boolean(reviewTranscriptSnapshot()) });
}

function updateReviewTabs() {
  const workspace = $('review-workspace');
  if (workspace) updateAnalysisTabs(workspace, $('review-tabs'), $('review-divider'), 'review-heading');
}

function updateAnalysisTabs(workspace, tabs, divider, headingId) {
  const open = workspace.hasAttribute('data-analysis-open');
  const useTabs = open && narrowAnalysis.matches;
  tabs.hidden = !useTabs;
  divider.hidden = !open || useTabs;
  for (const tab of tabs.querySelectorAll('[role="tab"]')) {
    const name = tab.dataset.tab;
    const selected = name === workspace.dataset.tab;
    const panel = $(tab.getAttribute('aria-controls'));
    const isTranscript = name === 'transcript';
    tab.setAttribute('aria-selected', String(selected));
    tab.tabIndex = selected ? 0 : -1;
    panel.hidden = (!isTranscript && !open) || (useTabs && !selected);
    panel.setAttribute('role', useTabs ? 'tabpanel' : 'region');
    panel.tabIndex = useTabs || open ? 0 : -1;
    panel.removeAttribute('aria-labelledby');
    panel.removeAttribute('aria-label');
    if (useTabs) panel.setAttribute('aria-labelledby', tab.id);
    else if (isTranscript) panel.setAttribute('aria-labelledby', headingId);
    else panel.setAttribute('aria-label', t('assistantAnalysisResult'));
  }
}
narrowAnalysis.addEventListener('change', updateReviewTabs);

function bindAnalysisDivider(workspace, divider) {
  const panes = divider.parentElement;
  const min = Number(divider.getAttribute('aria-valuemin'));
  const max = Number(divider.getAttribute('aria-valuemax'));
  let pointerOffset = 0;

  const resize = percent => {
    const split = Math.max(min, Math.min(max, Math.round(percent)));
    workspace.style.setProperty('--transcript-share', `${split}fr`);
    workspace.style.setProperty('--analysis-share', `${100 - split}fr`);
    divider.setAttribute('aria-valuenow', String(split));
  };

  divider.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    const { left, width } = divider.getBoundingClientRect();
    pointerOffset = event.clientX - left - width / 2;
    divider.setPointerCapture(event.pointerId);
    divider.focus({ preventScroll: true });
    event.preventDefault();
  };
  divider.onpointermove = event => {
    if (!divider.hasPointerCapture(event.pointerId) || divider.hidden) return;
    const { left, width } = panes.getBoundingClientRect();
    const railWidth = divider.offsetWidth;
    resize((event.clientX - left - pointerOffset - railWidth / 2) / (width - railWidth) * 100);
  };
  divider.onkeydown = event => {
    const value = Number(divider.getAttribute('aria-valuenow'));
    const next = { ArrowLeft: value - 2, ArrowRight: value + 2, Home: min, End: max }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    resize(next);
  };
}

function renderAssistantResult(result, text) {
  if (renderedAssistantText.get(result) === text) return;
  result.innerHTML = assistantMarkdown.render(text);
  renderedAssistantText.set(result, text);
}

function showArchiveState() {
  const button = $('archive-recording');
  const busy = detail.archived ? pendingRecordingDeletes.has(detail.id) : pendingReviewArchives.has(detail.id);
  button.setAttribute('aria-disabled', String(busy));
  button.className = detail.archived ? 'square quiet delete-recording' : 'square quiet';
  const action = detail.archived ? 'deleteRecording' : busy ? 'archiveBusy' : 'archive';
  setIconAction(button, t(action), detail.archived ? 'trash' : 'archive');
}

function renderReviewContent() {
  const rowList = $('review-lines');
  const transcript = (raw ? detail.raw_utterances : detail.segments) ?? [];
  const date = detail.started_at_ms;
  $('review-heading').textContent = raw ? t('rawTranscript') : t('transcript');
  $('recording-meta').textContent = [
    date == null ? '' : `${localDate.format(date)} · ${localTime.format(date)}`,
    detail.archived ? t('archived') : t('temporary'),
  ].filter(Boolean).join('  ·  ');
  const rawToggle = $('raw-toggle');
  rawToggle.textContent = raw ? t('showFormatted') : t('showRaw');
  rawToggle.disabled = detail.state === 'failed';
  showArchiveState();
  const blocks = [];
  transcript.forEach((segment, index) => {
    const previous = blocks.at(-1);
    if (!raw && segment.speaker_id && segment.speaker_id === previous?.speakerId) {
      previous.texts.push(segment.text);
    } else {
      blocks.push({
        startIndex: index,
        speakerId: segment.speaker_id,
        texts: [segment.text],
      });
    }
  });
  if (rowList.contains(tooltipAnchor)) hideTooltip();
  rowList.innerHTML = blocks.map(({ startIndex, speakerId: id, texts }) => {
    const stamp = clock(transcript[startIndex].start_ms);
    const name = speakerName(id);
    const color = id ? ['#008c72', '#8564ce', '#ae5a1c', '#3e73ac', '#b1497c'][[...id].reduce((sum, char) => sum + char.charCodeAt(0), 0) % 5] : '#859398';
    return `<article class="review-line">
      <div class="segment-meta">
      ${raw ? '' : `<span class="dot" style="color:${color}" aria-hidden="true"></span><span class="speaker-name">${escape(name)}</span>
      ${id ? `<button class="square quiet" type="button" data-speaker="${escape(id)}" ${tooltipAttributes('renameSpeaker', t('renamePerson', { name }))}>${icon('edit')}</button>` : ''}`}
      <button class="quiet stamp time" type="button" data-segment="${startIndex}" aria-label="${t('playFrom', { stamp })}">${stamp}</button>
      </div><p>${texts.map(escape).join(' ')}</p>
    </article>`;
  }).join('') || empty(raw ? t('emptyRaw') : t('emptyTranscript'), t('emptyTranscriptHint'));
  const rows = rowList.querySelectorAll('article');
  reviewRowsBySegment = blocks.flatMap(({ texts }, index) => texts.map(() => rows[index]));
  highlighted = null;
  updatePlayer();
}

function reviewClick(event) {
  const button = event.target.closest('button');
  if (!button) return;
  if (button.dataset.speaker) {
    openRename(button.dataset.speaker);
  } else if (button.dataset.segment !== undefined) {
    const segments = raw ? detail.raw_utterances : detail.segments;
    seek(segments[Number(button.dataset.segment)].start_ms, true);
  }
}

function updatePlayer() {
  if (view !== 'review' || !detail) return;
  const position = seekPending?.ms ?? ((audio.currentTime || 0) * 1000);
  const duration = detail.duration_ms ?? (Math.round(audio.duration * 1000) || 0);
  const play = $('play');
  const action = audio.paused ? t('play') : t('pausePlayback');
  setIconAction(play, action, audio.paused ? 'play' : 'pause');
  play.disabled = !duration || Boolean(audio.error);
  const slider = $('seek');
  slider.max = String(Math.max(0, duration));
  slider.value = String(position);
  const progress = duration > 0 ? Math.max(0, Math.min(1, position / duration)) : 0;
  slider.style.setProperty('--seek-progress', `${progress * 100}%`);
  slider.setAttribute('aria-valuetext', t('elapsedOfTotal', { position: clock(position), duration: clock(duration) }));
  slider.disabled = play.disabled;
  $('play-clock').textContent = `${clock(position)} / ${clock(duration)}`;
  const volumeIcon = audio.muted || !audio.volume ? 'mute' : 'speaker';
  const volumeToggle = $('volume-toggle');
  if (volumeToggle.dataset.icon !== volumeIcon) {
    volumeToggle.dataset.icon = volumeIcon;
    volumeToggle.innerHTML = icon(volumeIcon);
  }
  const segments = (raw ? detail.raw_utterances : detail.segments) ?? [];
  const index = position > 0 || !audio.paused || seekPending
    ? segments.findIndex(segment => segment.start_ms <= position && position < segment.end_ms)
    : -1;
  const current = reviewRowsBySegment[index];
  if (current !== highlighted) {
    highlighted?.classList.remove('current');
    highlighted?.removeAttribute('aria-current');
    current?.classList.add('current');
    current?.setAttribute('aria-current', 'true');
    highlighted = current;
  }
}

async function playAudio() {
  const id = detail?.id;
  try {
    await audio.play();
  } catch (error) {
    if (view === 'review' && detail?.id === id && error.name !== 'AbortError') {
      notify(t('playError'));
    }
  }
}

function seek(ms, play = false) {
  if (!detail || audio.error) return;
  const position = Math.max(0, Math.min(ms, detail.duration_ms ?? ms));
  if (audio.readyState < HTMLMediaElement.HAVE_METADATA) {
    seekPending = { ms: position, play };
    if (play) playAudio();
  } else {
    seekPending = null;
    audio.currentTime = position / 1000;
    if (play) playAudio();
  }
  updatePlayer();
}

audio.addEventListener('loadedmetadata', () => {
  if (seekPending) seek(seekPending.ms, seekPending.play);
  updatePlayer();
});
for (const kind of ['timeupdate', 'play', 'pause', 'ended', 'volumechange', 'seeked']) {
  audio.addEventListener(kind, updatePlayer);
}
audio.addEventListener('error', () => {
  if (view === 'review' && audio.hasAttribute('src')) {
    notify(t('audioLoadError'));
    updatePlayer();
  }
});

async function archiveRecording() {
  if (detail.archived || pendingReviewArchives.has(detail.id)) return;
  const id = detail.id;
  pendingReviewArchives.add(id);
  showArchiveState();
  notify();
  try {
    await saveRecordingToArchive(id);
    if (view === 'review' && detail?.id === id) {
      detail.archived = true;
      showArchiveState();
      const revision = routeVersion;
      try {
        await refreshDetail(id);
      } catch (error) {
        if (revision === routeVersion) notify(t('archivedRefreshError') + ' ' + describe(error));
      }
    }
  } catch (error) {
    if (view === 'review' && detail?.id === id) {
      notify(error.code === 'archive_failed' ? describe(error) : t('archiveError') + ' ' + describe(error));
    }
  } finally {
    pendingReviewArchives.delete(id);
    if (view === 'review' && detail?.id === id) showArchiveState();
  }
}

function saveRecordingToArchive(id) {
  return request(recordingPath(id) + '/archive', 'PUT');
}

function openDeleteRecording(id) {
  if (deleteDialog.open || pendingRecordingDeletes.has(id)) return;
  deleteTarget = id;
  hideTooltip();
  $('delete-recording-heading').textContent = t('deleteRecordingHeading');
  $('delete-recording-description').textContent = t('deleteRecordingDescription');
  $('cancel-delete-recording').textContent = t('cancel');
  $('delete-recording-error').hidden = true;
  setDeleteRecordingBusy(false);
  deleteDialog.showModal();
}

function setDeleteRecordingBusy(busy) {
  $('cancel-delete-recording').disabled = busy;
  const confirm = $('confirm-delete-recording');
  confirm.setAttribute('aria-disabled', String(busy));
  confirm.textContent = t(busy ? 'deleteRecordingBusy' : 'deleteRecordingConfirm');
}

function closeDeleteRecording({ restoreFocus = false } = {}) {
  const id = deleteTarget;
  deleteTarget = null;
  deleteDialog.close();
  if (restoreFocus && view === 'library') {
    (findLibraryAction(id, 'delete') || $('search')).focus({ preventScroll: true });
  }
}

function refreshRecordingDeleteAction(id) {
  if (view === 'review' && detail?.id === id) showArchiveState();
  if (view === 'library') {
    findLibraryAction(id, 'delete')?.setAttribute('aria-disabled', String(pendingRecordingDeletes.has(id)));
  }
}

function removeLibraryRecording(id) {
  const row = findLibraryAction(id, 'delete')?.closest('tr');
  if (row) {
    const neighbor = row.nextElementSibling || row.previousElementSibling;
    const nextControl = neighbor?.querySelector('[data-action="delete"], [data-action="open"]');
    if (row.contains(tooltipAnchor)) hideTooltip();
    row.remove();
    if (nextControl) nextControl.focus({ preventScroll: true });
    else {
      showRecordings([]);
      $(archivedOnly ? 'tab-archived' : 'tab-all').focus({ preventScroll: true });
    }
  }
  updateLibraryTabs();
  clearTimeout(libraryTimer);
  loadLibrary({ keepRows: true });
}

$('cancel-delete-recording').onclick = () => closeDeleteRecording({ restoreFocus: true });
deleteDialog.addEventListener('cancel', event => {
  event.preventDefault();
  if (!pendingRecordingDeletes.has(deleteTarget)) closeDeleteRecording({ restoreFocus: true });
});
$('delete-recording-form').onsubmit = async event => {
  event.preventDefault();
  const id = deleteTarget;
  if (!id || pendingRecordingDeletes.has(id)) return;

  const revision = routeVersion;
  const fromReview = view === 'review' && detail?.id === id;
  const position = fromReview ? (seekPending?.ms ?? audio.currentTime * 1000) : 0;
  pendingRecordingDeletes.add(id);
  setDeleteRecordingBusy(true);
  $('confirm-delete-recording').focus();
  $('delete-recording-error').hidden = true;
  refreshRecordingDeleteAction(id);
  // Release the audio file before Windows tries to remove the recording.
  if (fromReview) stopPlayer();

  let notice = t('deleteRecordingSuccess');
  try {
    await request(recordingPath(id), 'DELETE');
  } catch (error) {
    if (error.status === 404) {
      notice = t('recordingNotFound');
    } else {
      if (revision === routeVersion && fromReview && detail?.id === id) {
        audio.src = recordingPath(id) + '/audio';
        seek(position);
      }
      if (deleteTarget === id) {
        const message = $('delete-recording-error');
        message.textContent = t(error.status === 409 ? 'deleteRecordingUnarchived' : 'deleteRecordingRetry');
        message.hidden = false;
        setDeleteRecordingBusy(false);
      }
      return;
    }
  } finally {
    pendingRecordingDeletes.delete(id);
    refreshRecordingDeleteAction(id);
  }

  if (deleteTarget === id) closeDeleteRecording();
  if (archiveCount !== null) archiveCount = Math.max(0, archiveCount - 1);
  if (view === 'review' && detail?.id === id) {
    archivedOnly = true;
    libraryQuery = '';
    navigate('#thu-vien', true);
    $('tab-archived').focus({ preventScroll: true });
    notify(notice);
  } else if (view === 'library') {
    removeLibraryRecording(id);
    notify(notice);
  }
};

async function refreshDetail(id) {
  const revision = routeVersion;
  const { data } = await request(recordingPath(id));
  if (revision === routeVersion && view === 'review' && detail?.id === id) {
    detail = data;
    renderReviewContent();
  }
}

function openRename(id) {
  hideTooltip();
  renameTarget = { recording: detail.id, speaker: id };
  $('rename-id').textContent = id;
  const input = $('speaker-name');
  input.setCustomValidity('');
  input.value = speakerName(id);
  $('rename-error').hidden = true;
  dialog.showModal();
  input.select();
}

$('cancel-name').onclick = () => dialog.close();
$('speaker-name').oninput = event => { event.target.setCustomValidity(''); };
$('rename-form').onsubmit = async event => {
  event.preventDefault();
  if ($('save-name').disabled || !renameTarget) return;
  const input = $('speaker-name');
  const name = input.value.trim();
  const { recording, speaker } = renameTarget;
  if (!name) {
    input.setCustomValidity(t('enterName'));
    input.reportValidity();
    return;
  }
  $('save-name').disabled = true;
  $('rename-error').hidden = true;
  let saved = false;
  try {
    await request(recordingPath(recording) + '/speakers/' + encodeURIComponent(speaker), 'PUT', { name });
    saved = true;
    if (view === 'review' && detail?.id === recording) {
      detail.speaker_aliases = { ...detail.speaker_aliases, [speaker]: name };
      await refreshDetail(recording);
    }
    dialog.close();
    main.querySelector('[data-speaker="' + CSS.escape(speaker) + '"]')?.focus();
  } catch (error) {
    if (saved) {
      dialog.close();
      if (view === 'review' && detail?.id === recording) {
        renderReviewContent();
        notify(t('nameRefreshError') + ' ' + describe(error));
      }
    } else if (dialog.open) {
      $('rename-error').textContent = t('renameError') + ' ' + describe(error);
      $('rename-error').hidden = false;
    }
  } finally {
    $('save-name').disabled = false;
  }
};

function renderLibrary() {
  setView('library', `${newRecordingButton()}
    <span class="library-title">${icon('library')} ${t('library')}</span><span class="spacer"></span>
    <label class="search">${icon('search')}<input id="search" type="search" aria-label="${t('search')}" placeholder="${t('search')}"></label>`,
  `<div class="tabs" role="tablist" aria-label="${t('recordingFilters')}">
      <button id="tab-all" type="button" role="tab" aria-controls="library-results">${t('allRecordings')}</button>
      <button id="tab-archived" type="button" role="tab" aria-controls="library-results">${icon('archive')} <span id="archive-count"></span></button>
    </div>
    <section id="library-results" role="tabpanel">
      <p id="library-retention" class="library-retention">${t('retention')}</p>
      <div id="library-state" role="status"></div>
      <div id="recording-table"></div>
    </section>`);
  $('new-recording').onclick = openNewRecording;
  $('search').value = libraryQuery;
  $('search').oninput = event => {
    libraryQuery = event.target.value;
    libraryRequest?.abort();
    clearTimeout(libraryTimer);
    libraryTimer = setTimeout(loadLibrary, 220);
  };
  for (const [id, archived] of [['tab-all', false], ['tab-archived', true]]) {
    const tab = $(id);
    tab.onclick = () => selectLibraryTab(archived);
    tab.onkeydown = event => {
      if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
      event.preventDefault();
      const next = event.key === 'Home' ? false : event.key === 'End' ? true : !archived;
      selectLibraryTab(next);
      $(next ? 'tab-archived' : 'tab-all').focus();
    };
  }
  $('recording-table').addEventListener('click', event => {
    const button = event.target.closest('button[data-recording]');
    if (!button) return;
    const { recording, action } = button.dataset;
    if (action === 'archive') archiveLibraryRecording(recording, button);
    else if (action === 'delete') openDeleteRecording(recording);
    else navigate(`#ban-ghi/${recording}`);
  });
  updateLibraryTabs();
}

function selectLibraryTab(archived) {
  archivedOnly = archived;
  clearTimeout(libraryTimer);
  updateLibraryTabs();
  loadLibrary();
}

function updateLibraryTabs() {
  const selected = archivedOnly ? 'tab-archived' : 'tab-all';
  for (const id of ['tab-all', 'tab-archived']) {
    $(id).setAttribute('aria-selected', String(id === selected));
    $(id).tabIndex = id === selected ? 0 : -1;
  }
  $('library-results').setAttribute('aria-labelledby', selected);
  $('library-retention').hidden = archivedOnly;
  $('archive-count').textContent = archiveCount === null ? t('archived') : `${t('archived')} (${archiveCount})`;
}

async function archiveLibraryRecording(id, button) {
  if (pendingLibraryArchives.has(id)) return;
  pendingLibraryArchives.add(id);
  button.setAttribute('aria-disabled', 'true');
  notify();
  try {
    await saveRecordingToArchive(id);
  } catch {
    if (view === 'library') {
      findLibraryAction(id, 'archive')?.removeAttribute('aria-disabled');
      notify(t('archiveRetry'));
    }
    return;
  } finally {
    pendingLibraryArchives.delete(id);
  }
  if (view === 'review' && detail?.id === id) {
    detail.archived = true;
    showArchiveState();
  }
  if (view !== 'library') return;
  const archiveButton = findLibraryAction(id, 'archive');
  if (archiveButton) {
    if (document.activeElement === archiveButton) findLibraryAction(id, 'open')?.focus({ preventScroll: true });
    if (tooltipAnchor === archiveButton) hideTooltip();
    archiveButton.closest('tr').querySelector('.temp')?.remove();
    archiveButton.remove();
  }
  notify(t('archiveSuccess'));
  clearTimeout(libraryTimer);
  loadLibrary({ keepRows: true });
}

function findLibraryAction(id, action) {
  return $('recording-table').querySelector(`button[data-recording="${CSS.escape(id)}"][data-action="${action}"]`);
}

async function loadLibrary({ keepRows = false } = {}) {
  if (view !== 'library') return;
  libraryRequest?.abort();
  const controller = new AbortController();
  libraryRequest = controller;
  const params = new URLSearchParams();
  if (archivedOnly) params.set('archived', 'true');
  if (libraryQuery.trim()) params.set('q', libraryQuery.trim());
  if (!keepRows || !$('recording-table').childElementCount) {
    if ($('recording-table').contains(tooltipAnchor)) hideTooltip();
    $('library-state').innerHTML = empty(t('loadingRecordings'));
    $('recording-table').replaceChildren();
  }
  try {
    const { data } = await request('/v1/recordings?' + params, 'GET', undefined, controller.signal);
    if (view !== 'library' || libraryRequest !== controller || controller.signal.aborted) return;
    archiveCount = data.archived_count;
    updateLibraryTabs();
    showRecordings(data.recordings);
  } catch (error) {
    if (error.name === 'AbortError' || view !== 'library' || libraryRequest !== controller) return;
    $('library-state').innerHTML = empty(t('libraryError'), describe(error), true);
    $('retry').onclick = () => loadLibrary({ keepRows });
  }
}

function showRecordings(recordings) {
  const table = $('recording-table');
  if (table.contains(tooltipAnchor)) hideTooltip();
  const focused = document.activeElement.closest('button[data-recording]')?.dataset;
  const scrollLeft = table.firstElementChild?.scrollLeft ?? 0;
  if (!recordings.length) {
    table.replaceChildren();
    const searching = libraryQuery.trim();
    $('library-state').innerHTML = searching
      ? empty(t('noResults'), t('noResultsHint'))
      : archivedOnly
        ? empty(t('emptyArchive'), t('emptyArchiveHint'))
        : empty(t('emptyLibrary'), t('emptyLibraryHint'));
    if (focused) $('search').focus({ preventScroll: true });
    return;
  }
  $('library-state').replaceChildren();
  const sorted = [...recordings].sort((a, b) => b.started_at_ms - a.started_at_ms);
  table.innerHTML = `<div class="table-wrap"><table>
    <thead><tr><th scope="col">${t('recordingDate')}</th><th scope="col">${t('startTime')}</th><th scope="col">${t('duration')}</th>
    <th scope="col">${t('speakers')}</th><th scope="col" aria-label="${t('actions')}"></th></tr></thead>
    <tbody>${sorted.map(row => {
      const date = localDate.format(row.started_at_ms);
      const time = localTime.format(row.started_at_ms);
      const id = escape(row.id);
      const when = t('recordingWhen', { date, time });
      const names = row.speaker_labels?.map(({ speaker_id, alias }) => speakerName(speaker_id, alias)) ?? row.speaker_names;
      const archiveAction = row.archived
        ? `<button class="quiet library-icon delete-recording" type="button" data-recording="${id}" data-action="delete"
          ${tooltipAttributes('deleteRecording', t('deleteWhen', { when }))}${pendingRecordingDeletes.has(row.id) ? ' aria-disabled="true"' : ''}>${icon('trash')}</button>`
        : `<button class="quiet library-icon" type="button" data-recording="${id}" data-action="archive"
          ${tooltipAttributes('archive', t('archiveWhen', { when }))}${pendingLibraryArchives.has(row.id) ? ' aria-disabled="true"' : ''}>${icon('archive')}</button>`;
      return `<tr><td><div class="recording-date"><span class="file-icon">${icon('file')}</span>
      <span>${date}${row.archived ? '' : `<span class="temp">${t('temporary')}</span>`}</span></div></td>
      <td class="time">${time}</td><td class="time">${clock(row.duration_ms)}</td>
      <td>${escape(names?.join(', ') || '—')}</td>
      <td><div class="recording-actions">${archiveAction}<button class="quiet library-icon" type="button" data-recording="${id}" data-action="open"
        ${tooltipAttributes('openRecording', t('openWhen', { when }))}>${icon('next')}</button></div></td></tr>`;
    }).join('')}</tbody></table></div>`;
  table.firstElementChild.scrollLeft = scrollLeft;
  if (focused) {
    const { recording, action } = focused;
    (findLibraryAction(recording, action) || findLibraryAction(recording, 'open') || $('search')).focus({ preventScroll: true });
  }
}

function renderDetailPlaceholder(title, body = '', retry = false) {
  setView('loading', `${backButton()}
    <span class="spacer"></span>${libraryButton()}`,
  `<div class="section-head"><h1>${t('transcript')}</h1></div>${empty(title, body, retry)}`);
  $('back').onclick = () => navigate('');
  $('library-button').onclick = openLibrary;
  if (retry) $('retry').onclick = route;
}

async function route() {
  const revision = ++routeVersion;
  const hash = location.hash;
  const leftSettings = view === 'settings';
  if (hash === '#main') return;
  if (leftSettings) blurAssistantField();
  const review = /^#ban-ghi\/([a-f\d-]+)$/i.exec(hash);
  if (hash === '#cai-dat' && view === 'review') {
    reviewBeforeSettings = {
      id: detail.id,
      position: seekPending?.ms ?? audio.currentTime * 1000,
      raw,
    };
  } else if (hash !== '#cai-dat' && review?.[1].toLowerCase() !== reviewBeforeSettings?.id.toLowerCase()) {
    reviewBeforeSettings = null;
  }
  clearTimeout(libraryTimer);
  libraryRequest?.abort();
  stopPlayer();
  detail = null;
  if (dialog.open) dialog.close();
  if (deleteDialog.open) closeDeleteRecording();
  notify();
  if (hash === '#cai-dat') {
    renderSettings();
    window.scrollTo(0, 0);
    return;
  }
  if (hash === '#thu-vien') {
    renderLibrary();
    window.scrollTo(0, 0);
    await loadLibrary();
    return;
  }
  if (review) {
    const id = review[1];
    renderDetailPlaceholder(t('loadingRecording'));
    try {
      const { data } = await request(recordingPath(id));
      if (revision !== routeVersion) return;
      detail = data;
      const previousReview = reviewBeforeSettings;
      reviewBeforeSettings = null;
      const failed = detail.state === 'failed';
      raw = failed || (previousReview?.raw ?? false);
      renderReview();
      window.scrollTo(0, 0);
      if (previousReview) {
        seek(previousReview.position);
        $('settings-button').focus({ preventScroll: true });
      }
      if (failed) {
        const reason = detail.error ? detail.error + ' ' : '';
        notify(t('finalizeError') + ' ' + reason + t('rawAvailable'));
      }
    } catch (error) {
      if (revision !== routeVersion) return;
      renderDetailPlaceholder(t('openError'), error.status === 404
        ? t('expired') : describe(error), true);
    }
    return;
  }
  const live = /^#phien\/([a-f\d-]+)$/i.exec(hash);
  if (live && capture?.id === live[1] && !capture.terminal) {
    renderLive();
    if (!capture.stream) connect(capture);
    return;
  }
  renderReady();
  if (leftSettings) $('settings-button').focus({ preventScroll: true });
  try {
    const { data } = await request('/v1/sessions/active');
    if (revision !== routeVersion) return;
    ready = true;
    if (data) {
      setCapture(data);
      await navigate(`#phien/${data.id}`, true);
    } else if (live) {
      await navigate(`#ban-ghi/${live[1]}`, true);
    } else {
      updateReady();
    }
  } catch (error) {
    if (revision !== routeVersion) return;
    ready = true;
    updateReady();
    notify(t('sessionReadError') + ' ' + describe(error));
  }
}

document.querySelector('.skip').addEventListener('click', event => {
  event.preventDefault();
  main.focus();
});
document.addEventListener('pointerdown', event => {
  hideTooltip();
  if (view === 'review' && !$('volume').contains(event.target)) showVolume(false);
});
document.addEventListener('pointerover', event => {
  if (event.pointerType === 'touch') return;
  const button = event.target.closest('button[data-tooltip]');
  if (button && !button.contains(event.relatedTarget)) showTooltip(button);
});
document.addEventListener('pointerout', event => {
  if (tooltipAnchor?.contains(event.target) && !tooltipAnchor.contains(event.relatedTarget)
      && !tooltipAnchor.matches(':focus-visible')) hideTooltip();
});
document.addEventListener('focusin', event => {
  if (event.target.matches('button[data-tooltip]:focus-visible')) showTooltip(event.target);
});
document.addEventListener('focusout', event => {
  if (event.target === tooltipAnchor && !tooltipAnchor.matches(':hover')) hideTooltip();
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape') hideTooltip();
});
window.addEventListener('scroll', () => {
  if (tooltipAnchor) positionTooltip();
}, { capture: true, passive: true });
window.addEventListener('hashchange', route);
window.addEventListener('resize', () => {
  if (tooltipAnchor) positionTooltip();
  positionSourceMenu();
  positionAssistantMenu();
  fitVolumeSlider();
  updateCaptureControls();
  updatePlayer();
});
checkHealth();
function applyTheme() {
  document.documentElement.dataset.theme = uiTheme === 'system' ? (systemTheme.matches ? 'dark' : 'light') : uiTheme;
}
systemTheme.addEventListener('change', applyTheme);
const settingsRailLayout = matchMedia('(min-width: 701px)');
function updateSettingsTabOrientation() {
  $('settings-tabs')?.setAttribute('aria-orientation', settingsRailLayout.matches ? 'vertical' : 'horizontal');
}
settingsRailLayout.addEventListener('change', updateSettingsTabOrientation);

function bindTabs(container, select) {
  const tabs = [...container.querySelectorAll('[role="tab"]')];
  for (const tab of tabs) {
    tab.onclick = () => select(tab.dataset.tab);
    tab.onkeydown = event => {
      let index = tabs.indexOf(tab);
      const vertical = container.getAttribute('aria-orientation') === 'vertical';
      if (event.key === (vertical ? 'ArrowDown' : 'ArrowRight')) index = (index + 1) % tabs.length;
      else if (event.key === (vertical ? 'ArrowUp' : 'ArrowLeft')) index = (index + tabs.length - 1) % tabs.length;
      else if (event.key === 'Home') index = 0;
      else if (event.key === 'End') index = tabs.length - 1;
      else return;
      event.preventDefault();
      tabs[index].click();
      container.querySelector('[aria-selected="true"]').focus();
    };
  }
}
function blurAssistantField() {
  const active = document.activeElement;
  if (active?.closest('#assistant-form')) active.blur();
}

function assistantProfileName(profile) {
  return profile?.name || t('assistantDefaultProfile');
}

function bindAssistantProfiles() {
  const list = $('assistant-profile-list');
  const add = $('assistant-add-profile');
  const dialog = $('assistant-profile-dialog');
  const form = $('assistant-profile-form');
  const name = $('assistant-profile-name');
  const introduction = $('assistant-profile-introduction');
  const cancel = $('assistant-profile-cancel');
  const save = $('assistant-profile-save');
  const error = $('assistant-profile-error');
  let id;

  const open = profile => {
    hideTooltip();
    id = profile?.id ?? crypto.randomUUID();
    $('assistant-profile-heading').textContent = t(profile ? 'assistantEditProfile' : 'assistantAddProfile');
    name.value = profile ? assistantProfileName(profile) : '';
    introduction.value = profile?.introduction ?? '';
    error.hidden = true;
    dialog.showModal();
  };

  const render = () => {
    list.innerHTML = assistantProfiles.map(profile => `
      <li>
        <div>
          <strong>${escape(assistantProfileName(profile))}</strong>
          <p>${escape(profile.introduction)}</p>
        </div>
        <button type="button" class="square quiet" ${tooltipAttributes('assistantEditProfile')}>${icon('edit')}</button>
      </li>`).join('');
    list.hidden = !assistantProfiles.length;
    Array.from(list.querySelectorAll('button')).forEach((button, index) => {
      const profile = assistantProfiles[index];
      button.setAttribute('aria-label', `${t('assistantEditProfile')} · ${assistantProfileName(profile)}`);
      button.onclick = () => open(profile);
    });
  };

  add.onclick = () => open();
  cancel.onclick = () => dialog.close();
  dialog.oncancel = event => {
    if (save.disabled) event.preventDefault();
  };
  form.onsubmit = async event => {
    event.preventDefault();
    if (save.disabled) return;
    const draft = { name: name.value.trim(), introduction: introduction.value.trim() };
    if (!draft.name || !draft.introduction) {
      error.textContent = t('assistantProfileInvalid');
      error.hidden = false;
      (draft.name ? introduction : name).focus();
      return;
    }
    error.hidden = true;
    name.readOnly = introduction.readOnly = cancel.disabled = save.disabled = true;
    form.setAttribute('aria-busy', 'true');
    try {
      const { data } = await request(`/v1/settings/assistant/profiles/${id}`, 'PUT', draft);
      assistantProfiles = data.assistant_profiles;
      dialog.close();
      render();
      list.querySelectorAll('button')[assistantProfiles.findIndex(profile => profile.id === id)]?.focus();
    } catch (failure) {
      error.textContent = assistantError(failure, 'assistantProfileSaveError');
      error.hidden = false;
    } finally {
      name.readOnly = introduction.readOnly = cancel.disabled = save.disabled = false;
      form.removeAttribute('aria-busy');
    }
  };
  render();
}

function renderSettings() {
  blurAssistantField();
  let settings = assistantSettings;
  let compatible = settings.provider === 'compatible' ? settings : settings.compatible;
  let ollamaModelName = settings.provider === 'ollama' ? settings.model : settings.ollama?.model;
  let latestSave;
  let restoredKey;
  for (const entry of [assistantSaveFailed, assistantSaveActive, ...assistantSaveQueue]) {
    if (!entry) continue;
    latestSave = entry;
    settings = entry.draft;
    if (settings.provider === 'compatible') {
      compatible = { ...compatible, ...settings };
      restoredKey = entry.keyUpdate;
    } else {
      ollamaModelName = settings.model;
    }
  }
  const savedOllama = settings.provider === 'ollama';
  setView('settings', `<div class="settings-topbar">${backButton()}<h1 id="settings-heading" tabindex="-1">${t('settings')}</h1></div>`, `
    <div class="settings-workspace">
      <div id="settings-tabs" role="tablist" aria-label="${t('settings')}">
        <button type="button" role="tab" data-tab="display" id="settings-tab-display" aria-controls="settings-panel-display">${icon('display')}${t('displaySettings')}</button>
        <button type="button" role="tab" data-tab="assistant" id="settings-tab-assistant" aria-controls="settings-panel-assistant">${icon('sparkle')}${t('assistantSettings')}</button>
      </div>
      <div class="settings-content">
        <section id="settings-panel-display" role="tabpanel" aria-labelledby="settings-tab-display">
          <div class="theme-setting" role="radiogroup" aria-labelledby="settings-theme-label">
            <h2 id="settings-theme-label">${t('theme')}</h2>
            <div class="theme-options">${themes.map(theme => `<label class="theme-option">
              <input type="radio" name="ui-theme" value="${theme}" ${uiTheme === theme ? 'checked' : ''}>
              <span class="theme-card">
                <span class="theme-preview theme-preview-${theme}" aria-hidden="true"><span class="theme-window"></span></span>
                <span class="theme-caption">${t(theme)}<span class="theme-indicator" aria-hidden="true">${icon('check')}</span></span>
              </span>
            </label>`).join('')}</div>
          </div>
          <div class="settings-language-row">
            <div id="settings-language-label">${t('uiLanguage')}</div>
            <div class="language-options" role="radiogroup" aria-labelledby="settings-language-label">
              <label lang="vi"><input type="radio" name="ui-language" value="vi"><span>Tiếng Việt</span></label>
              <label lang="en"><input type="radio" name="ui-language" value="en"><span>English</span></label>
            </div>
          </div>
        </section>
        <section id="settings-panel-assistant" role="tabpanel" aria-labelledby="settings-tab-assistant">
          <form id="assistant-form" class="assistant-form">
            <section class="assistant-settings-section" aria-labelledby="assistant-connection-heading">
              <div class="assistant-connection-header">
                <h3 id="assistant-connection-heading">${t('assistantConnection')}</h3>
                <button id="assistant-test" class="square" type="button" ${tooltipAttributes('assistantTest')} aria-describedby="assistant-test-status">${icon('plug')}</button>
              </div>
              <div class="assistant-field assistant-provider">
                <label for="assistant-provider">${t('assistantProvider')}</label>
                <select id="assistant-provider">
                  <option value="compatible" ${savedOllama ? '' : 'selected'}>${t('assistantCompatible')}</option>
                  <option value="ollama" ${savedOllama ? 'selected' : ''}>Ollama</option>
                </select>
              </div>
              <div id="assistant-compatible-fields" class="assistant-connection-fields">
                <div class="assistant-field assistant-endpoint">
                  <label for="assistant-url">${t('apiBaseUrl')}</label>
                  <input id="assistant-url" type="url" placeholder="https://api.openai.com/v1" value="${escape(compatible?.base_url || '')}" autocomplete="off">
                </div>
                <div class="assistant-field">
                  <label for="assistant-model">${t('assistantModel')}</label>
                  <input id="assistant-model" value="${escape(compatible?.model || '')}" autocomplete="off">
                </div>
                <div class="assistant-field">
                  <label for="assistant-key">${t('assistantApiKey')}</label>
                  <input id="assistant-key" type="password" autocomplete="new-password" aria-describedby="assistant-key-hint">
                  <p id="assistant-key-hint" class="field-hint">${compatible?.has_api_key ? t('assistantKeySaved') : ''}</p>
                  <label id="assistant-clear-key-label" class="check-setting" ${compatible?.has_api_key ? '' : 'hidden'}><input id="assistant-clear-key" type="checkbox">${t('assistantClearKey')}</label>
                </div>
              </div>
              <div id="assistant-ollama-fields" class="assistant-field" hidden>
                <label for="assistant-ollama-model">${t('assistantModel')}</label>
                <div class="assistant-ollama-controls">
                  <select id="assistant-ollama-model" aria-describedby="assistant-ollama-status" required>
                    <option value="" disabled selected>${t('assistantOllamaSelect')}</option>
                  </select>
                  <button id="assistant-ollama-refresh" type="button">${t('assistantOllamaRefresh')}</button>
                </div>
                <p id="assistant-ollama-status" class="field-hint" role="status"></p>
              </div>
              <p id="assistant-test-status" role="status"></p>
            </section>
            <div class="assistant-settings-section">
              <div class="assistant-profiles">
                <button id="assistant-add-profile" type="button">${icon('plus')}${t('assistantAddProfile')}</button>
                <ul id="assistant-profile-list" hidden></ul>
              </div>
              <div class="assistant-automatic-row">
                <div>
                  <label for="assistant-auto">${t('assistantAutoPause')}</label>
                  <p id="assistant-privacy">${t('assistantPrivacy')}</p>
                </div>
                <input id="assistant-auto" type="checkbox" role="switch" aria-describedby="assistant-privacy" ${settings.auto_on_pause ? 'checked' : ''}>
              </div>
            </div>
            <div class="assistant-save-feedback" id="assistant-save-feedback">
              <p id="assistant-settings-status" role="status"></p>
              <button id="assistant-retry-save" type="button" hidden>${t('assistantRetrySave')}</button>
            </div>
          </form>
          <dialog id="assistant-profile-dialog" aria-labelledby="assistant-profile-heading">
            <form id="assistant-profile-form">
              <h2 id="assistant-profile-heading"></h2>
              <div class="assistant-field">
                <label for="assistant-profile-name">${t('assistantProfileName')}</label>
                <input id="assistant-profile-name" autocomplete="off" maxlength="80" required autofocus>
              </div>
              <div class="assistant-field">
                <label for="assistant-profile-introduction">${t('assistantProfileTask')}</label>
                <textarea id="assistant-profile-introduction" rows="4" required></textarea>
              </div>
              <p id="assistant-profile-error" role="alert" hidden></p>
              <div class="dialog-actions">
                <button id="assistant-profile-cancel" type="button">${t('cancel')}</button>
                <button id="assistant-profile-save" class="primary" type="submit">${t('assistantSaveProfile')}</button>
              </div>
            </form>
          </dialog>
        </section>
        <p id="settings-error" class="settings-error" role="alert" hidden></p>
      </div>
    </div>`);
  $('back').onclick = () => {
    if (history.state?.fromToolbar || history.state?.fromReady) history.back();
    else navigate('', true);
  };
  const select = name => {
    settingsTab = name;
    for (const tab of $('settings-tabs').querySelectorAll('[role="tab"]')) {
      tab.setAttribute('aria-selected', String(tab.dataset.tab === name));
      tab.tabIndex = tab.dataset.tab === name ? 0 : -1;
      $(tab.getAttribute('aria-controls')).hidden = tab.dataset.tab !== name;
    }
  };
  updateSettingsTabOrientation();
  bindTabs($('settings-tabs'), select);
  select(settingsTab);
  for (const input of main.querySelectorAll('[name="ui-language"]')) input.onchange = () => saveLanguage(input.value);
  updateLanguageOptions();
  if (settingsReadError) showSettingsError(t('settingsReadError'));
  bindAssistantProfiles();
  for (const input of main.querySelectorAll('[name="ui-theme"]')) input.onchange = () => saveTheme(input.value);
  const form = $('assistant-form');
  const provider = $('assistant-provider');
  const compatibleFields = $('assistant-compatible-fields');
  const ollamaFields = $('assistant-ollama-fields');
  const ollamaModel = $('assistant-ollama-model');
  const refresh = $('assistant-ollama-refresh');
  const modelStatus = $('assistant-ollama-status');
  const testButton = $('assistant-test');
  const testStatus = $('assistant-test-status');
  const url = $('assistant-url');
  const model = $('assistant-model');
  const key = $('assistant-key');
  const clearKey = $('assistant-clear-key');
  const auto = $('assistant-auto');
  const feedback = $('assistant-save-feedback');
  const saveStatus = $('assistant-settings-status');
  const retry = $('assistant-retry-save');
  let pendingKey = restoredKey?.applied ? undefined : restoredKey;
  let keyRevision = pendingKey?.revision ?? 0;
  let saveRevision = 0;
  let testRevision = 0;
  const setTestState = (state, message = '') => {
    testButton.dataset.state = state;
    testStatus.dataset.state = state;
    testStatus.textContent = message;
    if (state === 'testing') testButton.setAttribute('aria-disabled', 'true');
    else testButton.removeAttribute('aria-disabled');
    setIconAction(testButton, t(state === 'testing' ? 'assistantTesting' : 'assistantTest'),
      { testing: 'spinner', success: 'check' }[state] || 'plug');
  };
  const resetTestState = () => {
    testRevision++;
    setTestState('idle');
  };
  let desiredModel = ollamaModelName || '';
  let models = [];
  let discovery = 'idle';
  let discoveryError = '';
  const compatibleUrl = () => url.value.trim().replace(/\/+$/, '');
  const readDraft = () => {
    const draft = {
      provider: provider.value,
      model: provider.value === 'ollama' ? desiredModel : model.value.trim(),
      instructions: assistantSettings.instructions,
      auto_on_pause: auto.checked,
    };
    if (draft.provider === 'compatible') draft.base_url = compatibleUrl();
    return draft;
  };
  const setSaveState = (state, message = '') => {
    feedback.dataset.state = state;
    saveStatus.textContent = message;
    retry.hidden = state !== 'failure';
  };
  const syncKeyHint = () => {
    const saved = assistantSettings.provider === 'compatible' ? assistantSettings : assistantSettings.compatible;
    $('assistant-clear-key-label').hidden = !saved?.has_api_key;
    $('assistant-key-hint').textContent = saved?.has_api_key ? t('assistantKeySaved') : '';
  };
  const showSaveResult = entry => {
    syncKeyHint();
    if (entry.error) setSaveState('failure', assistantError(entry.error, 'assistantSaveError'));
    else if (entry.finished) setSaveState('success', t('assistantSaved'));
  };
  if (latestSave?.finished) showSaveResult(latestSave);
  if (latestSave && !latestSave.finished) {
    form.addEventListener('assistant-save-settled', () => {
      if (!saveRevision && latestSave.finished) showSaveResult(latestSave);
    });
  }
  const commit = () => {
    const revision = ++saveRevision;
    const draft = readDraft();
    if (draft.provider === 'compatible' && !url.validity.valid) {
      setSaveState('invalid', t('assistantInvalidEndpoint'));
      return;
    }
    const keyUpdate = draft.provider === 'compatible' && pendingKey?.baseUrl === draft.base_url ? pendingKey : undefined;
    setSaveState('idle');
    enqueueAssistantSave(draft, keyUpdate, (error, appliedKey) => {
      if (!form.isConnected) return;
      if (appliedKey && pendingKey === appliedKey && appliedKey.revision === keyRevision) {
        key.value = '';
        lastValues.set(key, '');
        clearKey.checked = false;
        pendingKey = undefined;
      }
      syncKeyHint();
      if (revision !== saveRevision) return;
      if (error) setSaveState('failure', assistantError(error, 'assistantSaveError'));
      else setSaveState('success', t('assistantSaved'));
    });
  };
  const syncForm = () => {
    const isOllama = provider.value === 'ollama';
    compatibleFields.hidden = isOllama;
    ollamaFields.hidden = !isOllama;
    for (const input of compatibleFields.querySelectorAll('input')) input.disabled = isOllama;
    ollamaModel.disabled = !isOllama || discovery !== 'ready';
    refresh.disabled = !isOllama || discovery === 'loading';
    const modelUnavailable = isOllama && (discovery !== 'ready' || !ollamaModel.value);
    testButton.disabled = modelUnavailable;
    $('assistant-privacy').textContent = t(isOllama ? 'assistantOllamaPrivacy' : 'assistantPrivacy');
    const statusKey = {
      loading: 'assistantOllamaLoading',
      empty: 'assistantOllamaEmpty',
      unavailable: discoveryError,
    }[discovery] || (discovery === 'ready' && desiredModel && !models.includes(desiredModel) ? 'assistantOllamaMissing' : '');
    modelStatus.textContent = statusKey ? t(statusKey) : '';
  };
  const loadOllamaModels = async () => {
    if (discovery === 'loading') return;
    discovery = 'loading';
    syncForm();
    try {
      const { data } = await request('/v1/settings/assistant/ollama/models');
      models = data.models;
      discovery = models.length ? 'ready' : 'empty';
    } catch (error) {
      models = [];
      discovery = 'unavailable';
      discoveryError = error.code === 'ollama_invalid_response' ? 'assistantOllamaInvalidResponse' : 'assistantOllamaUnavailable';
    }
    if (!form.isConnected) return;
    const previousModel = ollamaModel.value;
    const placeholder = new Option(t('assistantOllamaSelect'), '');
    placeholder.disabled = true;
    ollamaModel.replaceChildren(placeholder, ...models.map(name => new Option(name, name)));
    ollamaModel.value = models.includes(desiredModel) ? desiredModel : '';
    if (provider.value === 'ollama' && ollamaModel.value !== previousModel) resetTestState();
    syncForm();
  };
  provider.onchange = () => {
    syncForm();
    commit();
    if (provider.value === 'ollama') loadOllamaModels();
  };
  ollamaModel.onchange = () => {
    desiredModel = ollamaModel.value;
    syncForm();
    commit();
  };
  auto.onchange = commit;
  clearKey.onchange = () => {
    if (!clearKey.checked) return;
    pendingKey = { value: '', baseUrl: compatibleUrl(), revision: keyRevision };
    commit();
  };
  const lastValues = new Map([url, model, key].map(input => [input, input.value]));
  for (const input of lastValues.keys()) input.onblur = () => {
    if (lastValues.get(input) === input.value) return;
    lastValues.set(input, input.value);
    if (input === url && url.validity.valid && pendingKey?.baseUrl !== compatibleUrl()) {
      pendingKey = undefined;
      clearKey.checked = false;
      key.value = '';
      lastValues.set(key, '');
    }
    if (input === key) {
      const value = key.value.trim();
      pendingKey = value ? { value, baseUrl: compatibleUrl(), revision: keyRevision } : undefined;
      clearKey.checked = false;
      if (!value) return;
    }
    commit();
  };
  retry.onclick = commit;
  refresh.onclick = loadOllamaModels;
  form.addEventListener('input', event => {
    if (event.target === key || event.target === clearKey) keyRevision++;
    resetTestState();
  });
  form.addEventListener('change', resetTestState);
  form.onsubmit = event => event.preventDefault();
  testButton.onclick = async () => {
    if (testButton.dataset.state === 'testing') return;
    const draft = readDraft();
    if (draft.provider === 'compatible') {
      if (!url.reportValidity() || !draft.base_url) {
        setTestState('failure', t('assistantInvalidEndpoint'));
        return;
      }
      if (!draft.model) {
        setTestState('failure', t('assistantInvalidConfig'));
        return;
      }
      if (pendingKey && !pendingKey.applied && pendingKey.baseUrl === draft.base_url) draft.api_key = pendingKey.value;
    } else if (testButton.disabled) return;
    const revision = testRevision;
    setTestState('testing', t('assistantTesting'));
    try {
      await request('/v1/settings/assistant/test', 'POST', draft);
      if (form.isConnected && revision === testRevision) setTestState('success', t('assistantTestPassed'));
    } catch (error) {
      if (form.isConnected && revision === testRevision) setTestState('failure', assistantError(error, 'assistantTestError'));
    }
  };
  syncForm();
  if (savedOllama) loadOllamaModels();
}
async function saveTheme(theme) {
  if (themeBusy) return;
  themeBusy = true;
  for (const input of main.querySelectorAll('[name="ui-theme"]')) input.disabled = true;
  showSettingsError();
  try {
    const { data } = await request('/v1/settings/ui-theme', 'PUT', { ui_theme: theme });
    uiTheme = themes.includes(data.ui_theme) ? data.ui_theme : theme;
    applyTheme();
  } catch {
    if (view === 'settings') showSettingsError(t('themeSaveError'));
  } finally {
    themeBusy = false;
    for (const input of main.querySelectorAll('[name="ui-theme"]')) {
      input.disabled = false;
      input.checked = input.value === uiTheme;
    }
  }
}
function assistantError(error, fallback) {
  return t(assistantErrorMessages[error.code] || fallback);
}
function enqueueAssistantSave(draft, keyUpdate, complete) {
  const latest = assistantSaveQueue.at(-1);
  const entry = { draft, keyUpdate, complete };
  // Keep provider and URL transitions in order because the server stores profiles
  // separately and retains a compatible key only for the same URL.
  if (latest?.draft.provider === draft.provider && latest.draft.base_url === draft.base_url) {
    assistantSaveQueue[assistantSaveQueue.length - 1] = entry;
  } else {
    assistantSaveQueue.push(entry);
  }
  if (!assistantSaveRunning) drainAssistantSaves();
}

async function drainAssistantSaves() {
  assistantSaveRunning = true;
  try {
    while (assistantSaveQueue.length) {
      const entry = assistantSaveQueue.shift();
      assistantSaveActive = entry;
      const { draft, keyUpdate, complete } = entry;
      const body = { ...draft };
      const pending = keyUpdate && !keyUpdate.applied ? keyUpdate : undefined;
      if (pending) body.api_key = pending.value;
      try {
        const { data } = await request('/v1/settings/assistant', 'PUT', body);
        assistantSettings = { ...assistantSettings, ...data.assistant };
        assistantSaveFailed = undefined;
        if (pending) {
          pending.applied = true;
          pending.value = '';
        }
      } catch (error) {
        entry.error = error;
        assistantSaveFailed = entry;
      }
      entry.finished = true;
      assistantSaveActive = undefined;
      delete entry.complete;
      complete(entry.error, entry.error ? undefined : pending);
      $('assistant-form')?.dispatchEvent(new Event('assistant-save-settled'));
    }
  } finally {
    assistantSaveRunning = false;
  }
}

loadSettings().then(route);
function transcriptSnapshot(session = capture) {
  return session ? [...session.lines.values()].map(line => String(line.text || '').trim()).filter(Boolean).join('\n') : '';
}
function assistantState(session = capture) {
  return session.ai ||= { open: false, text: '', snapshot: '', error: '' };
}
function mountAssistant() {
  const workspace = $('live-workspace');
  const trigger = $('live-analyze');
  const ai = assistantState();
  bindAnalysisDivider(workspace, $('live-divider'));
  bindTabs($('live-tabs'), name => {
    workspace.dataset.tab = ai.tab = name;
    updateLiveTabs();
  });
  const close = () => {
    const scrollTop = narrowAnalysis.matches ? 0 : $('live-panel-transcript').scrollTop;
    ai.request?.abort();
    ai.request = null;
    ai.pending = '';
    ai.waitingForTranscript = false;
    ai.enabled = false;
    ai.open = false;
    updateLiveAnalysisView();
    updateAssistant();
    window.scrollTo(0, scrollTop);
    if (!trigger.disabled) trigger.focus({ preventScroll: true });
  };
  bindAssistantPicker(trigger, profileId => {
    Object.assign(ai, {
      enabled: true,
      selectedProfileId: profileId,
      text: '',
      snapshot: '',
      error: '',
      copied: false,
      copyError: false,
    });
    openLiveAnalysis(ai);
    analyzeTranscript();
  }, { toggleOpen: () => ai.open, closeAnalysis: close });
  trigger.setAttribute('aria-controls', 'assistant-profile-menu live-panel-assistant');
  workspace.addEventListener('keydown', event => {
    if (event.key === 'Escape' && ai.open) {
      event.preventDefault();
      close();
    }
  });
  $('assistant-copy').onclick = async () => {
    const session = capture;
    const ai = assistantState(session);
    try {
      await navigator.clipboard.writeText(ai.text);
      if (capture === session) {
        ai.copied = true;
        ai.copyError = false;
        updateAssistant();
      }
    } catch {
      if (capture === session) {
        ai.copyError = true;
        updateAssistant();
      }
    }
  };
  updateLiveAnalysisView();
  updateAssistant();
}

function openLiveAnalysis(ai) {
  if (ai.open) return;
  const scrollTop = window.scrollY;
  ai.open = true;
  ai.tab = 'analysis';
  updateLiveAnalysisView();
  if (view !== 'live') return;
  if (narrowAnalysis.matches) window.scrollTo(0, 0);
  else $('live-panel-transcript').scrollTop = scrollTop;
}

function updateLiveAnalysisView() {
  const workspace = $('live-workspace');
  if (!workspace) return;
  const ai = assistantState();
  workspace.toggleAttribute('data-analysis-open', ai.open);
  workspace.dataset.tab = ai.open ? ai.tab : 'transcript';
  setIconAction($('live-analyze'), t(ai.open ? 'assistantCloseAnalysis' : 'assistantAnalyze'), 'sparkle');
  updateCaptureControls();
  updateLiveTabs();
}

function updateLiveTabs() {
  const workspace = $('live-workspace');
  if (workspace) updateAnalysisTabs(workspace, $('live-tabs'), $('live-divider'), 'live-heading');
}
narrowAnalysis.addEventListener('change', updateLiveTabs);
function assistantConfigured() {
  return Boolean(assistantSettings.model && (assistantSettings.provider === 'ollama' || assistantSettings.base_url));
}

function positionAssistantMenu() {
  const menu = $('assistant-profile-menu');
  if (!menu?.matches(':popover-open')) return;
  const anchor = $(menu.dataset.trigger).getBoundingClientRect();
  const viewport = document.documentElement;
  const below = viewport.clientHeight - anchor.bottom - 16;
  const above = anchor.top - 16;
  menu.style.maxHeight = `${Math.max(0, Math.max(above, below))}px`;
  const top = menu.offsetHeight <= below || below >= above
    ? anchor.bottom + 8 : anchor.top - menu.offsetHeight - 8;
  const left = Math.min(anchor.left, viewport.clientWidth - menu.offsetWidth - 8);
  menu.style.top = `${Math.max(8, top)}px`;
  menu.style.left = `${Math.max(8, left)}px`;
}

function bindAssistantPicker(trigger, choose, { hasTranscript = () => true, toggleOpen, closeAnalysis } = {}) {
  trigger.setAttribute('aria-haspopup', 'menu');
  trigger.setAttribute('aria-expanded', 'false');
  trigger.setAttribute('aria-controls', 'assistant-profile-menu');
  trigger.setAttribute('popovertarget', 'assistant-profile-menu');
  trigger.insertAdjacentHTML('afterend', `<div id="assistant-profile-menu" popover role="menu" aria-label="${t('assistantChooseProfile')}"></div>`);
  const menu = $('assistant-profile-menu');
  menu.dataset.trigger = trigger.id;

  const close = () => {
    menu.hidePopover();
    trigger.focus({ preventScroll: true });
  };
  const open = (last = false) => {
    if (trigger.disabled || trigger.getAttribute('aria-disabled') === 'true' || toggleOpen?.()) return;
    if (!assistantConfigured() || !hasTranscript()) {
      choose(null);
      return;
    }
    const profiles = assistantProfiles.length ? assistantProfiles : [null];
    menu.replaceChildren(...profiles.map(profile => {
      const option = document.createElement('button');
      option.type = 'button';
      option.tabIndex = -1;
      option.setAttribute('role', 'menuitem');
      option.textContent = assistantProfileName(profile);
      option.onclick = () => {
        close();
        choose(profile?.id ?? null);
      };
      return option;
    }));
    hideTooltip();
    menu.showPopover({ source: trigger });
    positionAssistantMenu();
    (last ? menu.lastElementChild : menu.firstElementChild).focus();
  };
  trigger.onclick = event => {
    event.preventDefault();
    if (menu.matches(':popover-open')) close();
    else if (toggleOpen?.()) closeAnalysis();
    else open();
  };
  trigger.addEventListener('keydown', event => {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    event.preventDefault();
    open(event.key === 'ArrowUp');
  });
  menu.addEventListener('toggle', () => {
    trigger.setAttribute('aria-expanded', String(menu.matches(':popover-open')));
  });
  menu.addEventListener('keydown', event => {
    if (event.key === 'Escape' || event.key === 'Tab') {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
      }
      close();
      return;
    }
    const options = Array.from(menu.children);
    const index = options.indexOf(document.activeElement);
    const next = {
      ArrowDown: (index + 1) % options.length,
      ArrowUp: (index + options.length - 1) % options.length,
      Home: 0,
      End: options.length - 1,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    options[next].focus();
  });
}

async function requestAnalysis(transcript, assistantId, signal) {
  const { data } = await request('/v1/assistant/analyze', 'POST', { transcript, assistant_id: assistantId }, signal);
  if (typeof data?.text !== 'string' || !data.text.trim()) throw { code: 'assistant_invalid_response' };
  return data.text;
}
function updateAssistant() {
  if (view !== 'live' || !capture || !$('assistant-status')) return;
  const ai = assistantState();
  if (!ai.open) return;
  const busy = Boolean(ai.request);
  const showResult = !busy && Boolean(ai.text);
  const result = $('assistant-result');
  result.hidden = $('assistant-copy').hidden = !showResult;
  $('live-panel-assistant').toggleAttribute('data-analysis-loading', busy);
  let key = '';
  if (busy) key = 'assistantAnalyzing';
  else if (!assistantConfigured()) key = 'assistantUnconfigured';
  else if (ai.copyError) key = 'assistantCopyError';
  else if (ai.copied) key = 'assistantCopied';
  else if (ai.waitingForTranscript) key = 'assistantEmptyTranscript';
  else if (ai.text && transcriptSnapshot() !== ai.snapshot) key = 'assistantStale';
  const status = ai.error || (key ? t(key) : '');
  if ($('assistant-status').textContent !== status) $('assistant-status').textContent = status;
  renderAssistantResult(result, ai.text);
}

async function analyzeTranscript(pendingSnapshot) {
  const session = capture;
  if (!session || session.terminal || !['recording', 'paused'].includes(session.state)) return;
  const ai = assistantState(session);
  if (!assistantConfigured()) {
    updateAssistant();
    return;
  }
  const transcript = pendingSnapshot ?? transcriptSnapshot(session);
  if (!transcript) {
    ai.waitingForTranscript = ai.open;
    updateAssistant();
    return;
  }
  if (ai.request) {
    ai.pending = transcript !== ai.inflight ? transcript : '';
    return;
  }
  if (transcript === ai.snapshot) return;
  const profileId = ai.enabled ? ai.selectedProfileId : assistantProfiles[0]?.id ?? null;
  const controller = new AbortController();
  ai.request = controller;
  ai.inflight = transcript;
  ai.waitingForTranscript = false;
  ai.error = '';
  ai.copied = false;
  ai.copyError = false;
  openLiveAnalysis(ai);
  updateAssistant();
  try {
    const text = await requestAnalysis(transcript, profileId, controller.signal);
    if (capture !== session || session.terminal || ai.request !== controller) return;
    ai.text = text;
    ai.snapshot = transcript;
  } catch (error) {
    if (capture === session && !session.terminal && ai.request === controller) ai.error = assistantError(error, 'assistantAnalysisError');
  } finally {
    if (ai.request === controller) {
      ai.request = null;
      const pending = ai.pending;
      ai.pending = '';
      if (capture === session && !session.terminal) {
        updateAssistant();
        if (pending && session.state === 'paused') analyzeTranscript(pending);
      }
    }
  }
}
