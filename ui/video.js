/* The summary video (change summary-video): the row on the start page, the dialog for a finished piece, the panel beside an
   open piece (progress, failure, player), the video job in Processing and the Voice section of Settings. app.js loads after
   this file and calls it; the listeners are set by bindVideo(). */
'use strict';
// Every word exists in English and in Vietnamese and is shown in the language of the interface (INTERFACE_LANGUAGE in app.js,
// English: owner decision Q-01), whatever the Settings language is. One entry for each language: a word that is
// missing in one of them is a fault (summary-video-piece.spec.js compares the two).
const VIDEO_TEXT={
  en:{name:'Summary video',off:'Off',upright:'Upright 9:16',wide:'Wide 16:9',voice:'Voice',on:'On',voiceOff:'Off',
    // The background music.
    music:'Background music',noMusic:'No music',autoMusic:'Automatic, to match the content',ownMusic:name=>`My file: ${name}`,pickMusic:'Use my own file…',
    rowMusic:'The video has only music. You can add the voice later.',rowNoVoiceMusic:'No voice service is set up, so the video has only music.',
    uploadBad:'Choose an MP3, M4A, WAV, OGG or FLAC file.',uploadLarge:'This music file is larger than 20 MB. Choose a smaller one.',
    musicFact:(name,auto)=>`music: ${name}${auto?' (automatic)':''}`,creditLede:'This music needs its author named. Paste this into the description when you post the video:',copy:'Copy',copied:'Copied.',
    // The start row.
    rowOff:slides=>`A short video of the main ideas, made after the ${slides?'slides':'page'}.`,
    rowVoice:s=>`${s} reads the words aloud and can charge for it. Only the words to say are sent.`,rowSilent:'The video has no sound. You can add the voice later.',
    rowNoVoice:'No voice service is set up, so the video has no sound.',setUpVoice:'Set up the voice in Settings',setUpSoniox:'Add the Soniox key in Settings',
    estimate:' · summary video included',approveFirst:s=>`Give your approval for ${s} first, or turn the voice off.`,
    rowYesText:'I approve API requests for this page and its summary video. Hosted providers may charge.',
    rowYesVoice:s=>`I approve that ${s} reads the summary video aloud. ${s} can charge for it.`,
    rowYesBoth:s=>`I approve API requests for this page and its summary video, and that ${s} reads the video aloud. Hosted providers and ${s} can charge.`,
    unavailable:{browser_missing:'Install Microsoft Edge or Google Chrome to make a video.',browser_old:'Update Microsoft Edge to make a video.',browser_lacks_feature:'Update Microsoft Edge to make a video.',other:'This computer cannot make a video now.',unknown:'The app could not check whether this computer can make a video. Open this page again.'},
    // The dialog and the actions of a piece.
    make:'Make summary video',makeLede:'A short video of the main ideas, about a minute long. The piece itself does not change.',shape:'Shape',
    uprightHint:'for a phone',wideHint:'for a computer or a TV',voiceOnHint:s=>`${s} reads the words aloud`,voiceOffHint:'no voice',
    replaces:'The new video replaces the saved one of this shape.',create:'Create video',cancel:'Cancel',
    rewrite:'Write a new script',rewriteLede:'The AI writes the words of the video again.',
    rewriteWarn:'When the new script is ready, it replaces the saved script, the voice recordings and all videos of this piece. This cannot be undone.',rewriteGo:'Replace and create',
    outdatedWarn:'This piece changed after its script was written, so the saved script cannot be used.',
    yesText:'I approve API requests for this video. Hosted providers may charge.',
    yesVoice:s=>`I approve that ${s} reads this video aloud. ${s} can charge for it.`,
    yesBoth:s=>`I approve API requests for this video, and that ${s} reads it aloud. Hosted providers and ${s} can charge.`,
    yesFirst:'Give your approval first.',yesFirstVoice:s=>`Give your approval for ${s} first, or make the video without voice.`,
    // The panel.
    closePanel:'Close the summary video',player:(title,shape)=>`Summary video: ${title}, ${shape}`,shapes:'Shape of the video',save:'Save video',another:'Make another video',addVoice:'Add voice',
    facts:(time,voice,size,service,music)=>[time,voice?`with voice${service?` (${service})`:''}`:'no voice',music,size].filter(Boolean).join(' · '),readBy:s=>`Voice: ${s}`,minutes:(m,s)=>m?`${m} min ${s} s`:`${s} s`,
    waiting:'Waiting for the work before it',waitingAi:'The AI asked to wait. The video goes on by itself.',stop:'Cancel video',stopping:'Stopping…',
    count:(done,all)=>`Picture ${done} of ${all}`,closeNote:'You can close this piece. The video goes on.',failed:'Video failed',again:'Try again',silent:'Make without voice',useService:s=>`Use ${s} instead`,voiceSettings:'Open Services API Key',transcriptionSettings:'Open Services API Key',
    ready:'The summary video is ready.',cancelled:'The video was cancelled.',lost:'The video could not be loaded. Open the piece again.',
    steps:{prepare:'Getting ready',ffmpeg:'Installing FFmpeg',script:'Writing and checking the script',voice:'Reading aloud',draw:'Drawing',save:'Saving'},
    // The job in Processing.
    states:{queued:'Waiting',waiting_for_quota:'Waiting to try again',complete:'Video ready',failed:'Video failed',cancelled:'Cancelled'},
    stops:{script:'Script',voice:'Voice',draw:'Drawing',save:'Saving',ready:'Ready'},left:n=>`${n} ${n===1?'stop':'stops'} left`,pill:{queued:'Starting soon',complete:'Arrived · ready to watch',failed:'Stopped',cancelled:'Cancelled',waiting_for_quota:'Paused · goes on later'},
    jobKind:(shape,voice,service)=>`Summary video · ${shape} · ${voice?`with voice (${service})`:'no voice'}`,withVideo:shape=>`with a summary video, ${shape}`,open:'Open the piece with its video',pieceSafe:'The piece itself is complete and did not change.',details:'Technical details',
    // Settings.
    settingsLede:'A summary video can be read aloud. Set up the voice service here. You turn the voice on or off for each video.',
    serviceLegend:'Voice service',geminiHint:'Has a key of its own.',sonioxHint:'Uses the Soniox key of the transcription.',needsKey:'No key yet. Add it in Services API Key.',
    keyLabel:s=>`${s} API key`,keySet:'Key available',keyNone:'No key',keyPlaceholder:'Enter a key to save it',keyReplacePlaceholder:'Enter a new key to replace the saved one',saveKey:'Save key',replaceKey:'Replace key',removeKey:'Remove saved key',
    keyHint:'The key stays in the credential store of this computer. It is never shown again.',
    keyFromVariable:v=>`The key comes from this computer: the variable ${v}.`,savedGoesFirst:'A key that you save here is used instead.',variableGoesFirst:'While this variable is set, it is used, not a key that you save here.',
    sent:s=>`Only the words to say${s==='Soniox'?', their language':''} and the name of the voice go to ${s}. The source and the page are not sent.`,
    charge:s=>`${s} can charge your account for each video that it reads. Distill asks you before each one.`,
    keySaved:'The key for the voice is saved.',keyRemoved:'The key for the voice is removed.',keyEmpty:'Enter a key first.',keyFailed:'The key could not be saved. Try again.',
    scene:n=>` (Scene ${n})`,
    errors:{cancelled:()=>'The video was cancelled.',too_few_ideas:()=>'This piece has too few ideas for a summary video. A video needs at least four.',
      script_refused:()=>'The script did not match this piece, so no video was made. Try again.',
      voice_not_set_up:s=>s==='Soniox'?'No Soniox key is saved. Add it in Settings, under Services API Key, or make the video without voice.':'No key for the voice service is saved. Save the key in Settings, under Services API Key, or make the video without voice.',
      voice_key_refused:s=>`${s} did not accept the key. Replace the key in Settings, under Services API Key, then try again.`,
      voice_limit:s=>`${s} says that a limit of your account is reached. Wait or check your account, then try again.`,
      voice_limit_short:s=>`${s} says that it got too many requests in a short time. Wait a minute, then try again.`,
      voice_limit_day:s=>`${s} says that the limit of your account for today is used up. Try again tomorrow, or change to a paid or higher plan at ${s}.`,
      voice_no_credit:s=>`${s} says that your account has no credit left, or that its budget is used up. Add credit or check the billing at ${s}, then try again.`,
      voice_not_allowed:s=>`${s} does not allow this use for your account. Check the billing and the permissions of the key at ${s}, then try again.`,
      voice_failed:s=>`${s} could not make the sound. The finished parts are kept. Check the internet connection, then try again.`,
      voice_unknown:s=>`The app does not know whether ${s} made one part of the sound. If you try again, that part may be charged again.`,
      voice_bad_clip:s=>`One part of the sound from ${s} cannot be used. If you try again, that part may be charged again.`,
      paid_approval:s=>`${s} can charge for reading aloud, and this video has no approval for it. Give your approval and try again, or make the video without voice.`,
      browser_missing:()=>'A video needs Microsoft Edge or Google Chrome. Install one of them, then try again.',browser_old:()=>'Your browser is too old to make a video. Update Microsoft Edge, then try again.',
      browser_lacks_feature:()=>'This browser cannot draw the video. Update Microsoft Edge, then try again.',
      text_does_not_fit:()=>'A text is too long for its place in the video, so no video was made. Write a new script.',
      drawing_stopped:()=>'The drawing stopped before the end. Try again.',drawing_still:()=>'A part of the video did not move, so the video was not saved. Try again.',
      drawing_wrong_length:()=>'The video came out with the wrong length, so it was not saved. Try again.',too_large:()=>'The video file became too large, so it was not saved. Write a new script to get a shorter one.',
      ffmpeg_missing:()=>'FFmpeg, the tool that puts the video together, could not be installed. Check the internet connection, then try again.',
      sound_bad:()=>'The sound of the video did not pass its check, so no video was saved. Try again, or make the video without voice.',
      music_missing:()=>'The music that you chose is not there any more. Make another video and choose the music again.',music_bad:()=>'This music file cannot be used. Make another video and choose other music.',
      storage:()=>'The files of this piece or its video could not be read or saved. Check the disk and its free space, then try again.',running:()=>'A video of this piece is already being made. Wait for it, or cancel it first.',
      ai_sign_in:()=>'The AI that writes the script did not accept the sign-in or the key. Check it in Settings, then try again.',ai_missing:()=>'The AI that writes the script is not ready on this computer. Check it in Settings, then try again.',
      ai_answer:()=>'The AI gave an answer that the app cannot use. Try again.',ai_problem:()=>'The AI that writes the script had a problem. Try again later.',ai_unavailable:()=>'The AI that wrote this piece cannot be used now. Check it in Settings.',other:()=>'The video could not be made. Try again.'}},
  vi:{name:'Video tóm tắt',off:'Tắt',upright:'Dọc 9:16',wide:'Ngang 16:9',voice:'Giọng đọc',on:'Bật',voiceOff:'Tắt',
    music:'Nhạc nền',noMusic:'Không dùng nhạc',autoMusic:'Tự chọn theo nội dung',ownMusic:name=>`Tệp của bạn: ${name}`,pickMusic:'Chọn tệp của bạn…',
    rowMusic:'Video chỉ có nhạc nền. Bạn có thể thêm giọng đọc sau.',rowNoVoiceMusic:'Chưa cài dịch vụ giọng đọc nên video chỉ có nhạc nền.',
    uploadBad:'Hãy chọn tệp MP3, M4A, WAV, OGG hoặc FLAC.',uploadLarge:'Tệp nhạc này lớn hơn 20 MB. Hãy chọn tệp nhỏ hơn.',
    musicFact:(name,auto)=>`nhạc: ${name}${auto?' (tự chọn)':''}`,creditLede:'Bản nhạc này bắt buộc ghi tên tác giả. Khi đăng video, hãy dán đoạn sau vào phần mô tả:',copy:'Sao chép',copied:'Đã sao chép.',
    rowOff:slides=>`Video ngắn về các ý chính, được làm sau khi tạo xong ${slides?'slide':'bài'}.`,
    rowVoice:s=>`${s} đọc lời trong video và có thể tính phí. Chỉ lời cần đọc được gửi đi.`,rowSilent:'Video không có tiếng. Bạn có thể thêm giọng đọc sau.',
    rowNoVoice:'Chưa cài dịch vụ giọng đọc nên video không có tiếng.',setUpVoice:'Cài giọng đọc trong Cài đặt',setUpSoniox:'Nhập khóa Soniox trong Cài đặt',
    estimate:' · có kèm video tóm tắt',approveFirst:s=>`Hãy đánh dấu đồng ý dùng ${s} trước, hoặc tắt giọng đọc.`,
    rowYesText:'Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho bài này và video tóm tắt. Dịch vụ có thể tính phí.',
    rowYesVoice:s=>`Tôi đồng ý để ${s} đọc lời cho video tóm tắt. ${s} có thể tính phí.`,
    rowYesBoth:s=>`Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho bài này và video tóm tắt, và để ${s} đọc lời cho video. Dịch vụ AI và ${s} đều có thể tính phí.`,
    unavailable:{browser_missing:'Hãy cài Microsoft Edge hoặc Google Chrome để làm video.',browser_old:'Hãy cập nhật Microsoft Edge để làm video.',browser_lacks_feature:'Hãy cập nhật Microsoft Edge để làm video.',other:'Máy tính này hiện chưa làm được video.',unknown:'Chưa kiểm tra được máy tính này có làm được video không. Hãy mở lại trang này.'},
    make:'Tạo video tóm tắt',makeLede:'Một video ngắn về các ý chính, dài khoảng một phút. Bài của bạn không thay đổi.',shape:'Khung hình',
    uprightHint:'cho điện thoại',wideHint:'cho máy tính hoặc TV',voiceOnHint:s=>`${s} đọc lời trong video`,voiceOffHint:'không có giọng đọc',
    replaces:'Video mới sẽ thay video đã lưu cùng khung hình.',create:'Tạo video',cancel:'Hủy',
    rewrite:'Viết kịch bản mới',rewriteLede:'AI sẽ viết lại lời của video.',
    rewriteWarn:'Khi kịch bản mới viết xong, nó thay kịch bản đã lưu, các đoạn giọng đọc và mọi video của bài này. Không thể hoàn tác.',rewriteGo:'Thay và tạo mới',
    outdatedWarn:'Bài này đã thay đổi sau khi viết kịch bản, nên không dùng được kịch bản đã lưu.',
    yesText:'Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho video này. Dịch vụ có thể tính phí.',
    yesVoice:s=>`Tôi đồng ý để ${s} đọc lời cho video này. ${s} có thể tính phí.`,
    yesBoth:s=>`Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho video này, và để ${s} đọc lời. Dịch vụ AI và ${s} đều có thể tính phí.`,
    yesFirst:'Hãy đánh dấu đồng ý trước.',yesFirstVoice:s=>`Hãy đánh dấu đồng ý dùng ${s} trước, hoặc tạo video không có giọng đọc.`,
    closePanel:'Đóng video tóm tắt',player:(title,shape)=>`Video tóm tắt: ${title}, ${shape}`,shapes:'Khung hình của video',save:'Lưu video',another:'Tạo video khác',addVoice:'Thêm giọng đọc',
    facts:(time,voice,size,service,music)=>[time,voice?`có giọng đọc${service?` (${service})`:''}`:'không có giọng đọc',music,size].filter(Boolean).join(' · '),readBy:s=>`Giọng đọc: ${s}`,minutes:(m,s)=>m?`${m} phút ${s} giây`:`${s} giây`,
    waiting:'Đang chờ việc trước xong',waitingAi:'Dịch vụ AI yêu cầu chờ. Video sẽ tự chạy tiếp.',stop:'Hủy video',stopping:'Đang dừng…',
    count:(done,all)=>`Hình ${done} / ${all}`,closeNote:'Bạn có thể đóng bài này. Video vẫn được làm tiếp.',failed:'Chưa làm được video',again:'Thử lại',silent:'Tạo video không giọng đọc',useService:s=>`Dùng ${s} thay thế`,voiceSettings:'Mở Services API Key',transcriptionSettings:'Mở Services API Key',
    ready:'Video tóm tắt đã xong.',cancelled:'Đã hủy video.',lost:'Không tải được video. Hãy mở lại bài.',
    steps:{prepare:'Đang chuẩn bị',ffmpeg:'Đang cài FFmpeg',script:'Đang viết và kiểm tra kịch bản',voice:'Đang đọc lời',draw:'Đang vẽ hình',save:'Đang lưu'},
    states:{queued:'Đang chờ',waiting_for_quota:'Chờ để thử lại',complete:'Đã có video',failed:'Chưa làm được video',cancelled:'Đã hủy'},
    stops:{script:'Kịch bản',voice:'Giọng đọc',draw:'Vẽ hình',save:'Lưu',ready:'Xong'},left:n=>`Còn ${n} chặng`,pill:{queued:'Sắp bắt đầu',complete:'Đã xong · có thể xem',failed:'Đã dừng',cancelled:'Đã hủy',waiting_for_quota:'Tạm dừng · sẽ chạy tiếp'},
    jobKind:(shape,voice,service)=>`Video tóm tắt · ${shape} · ${voice?`có giọng đọc (${service})`:'không có giọng đọc'}`,withVideo:shape=>`kèm video tóm tắt, ${shape}`,open:'Mở bài có video',pieceSafe:'Bài của bạn đã hoàn tất và không thay đổi.',details:'Chi tiết kỹ thuật',
    settingsLede:'Video tóm tắt có thể có giọng đọc. Hãy cài dịch vụ giọng đọc ở đây. Bạn bật hoặc tắt giọng đọc cho từng video.',
    serviceLegend:'Dịch vụ giọng đọc',geminiHint:'Có khóa riêng.',sonioxHint:'Dùng khóa Soniox của phần chép lời.',needsKey:'Chưa có khóa. Hãy thêm ở mục Services API Key.',
    keyLabel:s=>`Khóa API của ${s}`,keySet:'Đã có khóa',keyNone:'Chưa có khóa',keyPlaceholder:'Nhập khóa để lưu',keyReplacePlaceholder:'Nhập khóa mới để thay khóa đã lưu',saveKey:'Lưu khóa',replaceKey:'Thay khóa',removeKey:'Xóa khóa đã lưu',
    keyHint:'Khóa nằm trong kho mật khẩu của máy tính này và không bao giờ được hiện lại.',
    keyFromVariable:v=>`Khóa lấy từ máy tính này: biến ${v}.`,savedGoesFirst:'Khóa bạn lưu ở đây sẽ được dùng thay cho khóa đó.',variableGoesFirst:'Khi biến này còn được đặt, khóa trong biến được dùng, không phải khóa bạn lưu ở đây.',
    sent:s=>`Chỉ lời cần đọc${s==='Soniox'?', ngôn ngữ của lời':''} và tên giọng đọc được gửi tới ${s}. Nguồn và bài của bạn không được gửi đi.`,
    charge:s=>`${s} có thể tính phí vào tài khoản của bạn cho mỗi video có giọng đọc. Distill hỏi bạn trước mỗi lần.`,
    keySaved:'Đã lưu khóa giọng đọc.',keyRemoved:'Đã xóa khóa giọng đọc.',keyEmpty:'Hãy nhập khóa trước.',keyFailed:'Không lưu được khóa. Hãy thử lại.',
    scene:n=>` (Cảnh ${n})`,
    errors:{cancelled:()=>'Đã hủy video.',too_few_ideas:()=>'Bài này có quá ít ý để làm video tóm tắt. Video cần ít nhất bốn ý.',
      script_refused:()=>'Kịch bản không khớp với bài này nên chưa có video. Hãy thử lại.',
      voice_not_set_up:s=>s==='Soniox'?'Chưa lưu khóa Soniox. Hãy nhập khóa trong Cài đặt, mục Services API Key, hoặc tạo video không giọng đọc.':'Chưa lưu khóa của dịch vụ giọng đọc. Hãy nhập khóa trong Cài đặt, mục Services API Key, hoặc tạo video không giọng đọc.',
      voice_key_refused:s=>`${s} không nhận khóa này. Hãy thay khóa trong Cài đặt, mục Services API Key, rồi thử lại.`,
      voice_limit:s=>`${s} báo tài khoản của bạn đã tới giới hạn. Hãy chờ hoặc kiểm tra tài khoản rồi thử lại.`,
      voice_limit_short:s=>`${s} báo đã nhận quá nhiều yêu cầu trong thời gian ngắn. Hãy chờ một phút rồi thử lại.`,
      voice_limit_day:s=>`${s} báo tài khoản của bạn đã dùng hết giới hạn của hôm nay. Hãy thử lại vào ngày mai, hoặc chuyển sang gói trả phí hay gói cao hơn của ${s}.`,
      voice_no_credit:s=>`${s} báo tài khoản của bạn đã hết tiền, hoặc đã dùng hết ngân sách. Hãy nạp thêm tiền hoặc kiểm tra phần thanh toán ở ${s} rồi thử lại.`,
      voice_not_allowed:s=>`${s} không cho phép tài khoản của bạn dùng chức năng này. Hãy kiểm tra phần thanh toán và quyền của khóa ở ${s} rồi thử lại.`,
      voice_failed:s=>`${s} chưa tạo được giọng đọc. Các phần đã xong vẫn được giữ. Hãy kiểm tra kết nối mạng rồi thử lại.`,
      voice_unknown:s=>`Ứng dụng không biết ${s} đã tạo xong một phần giọng đọc hay chưa. Nếu thử lại, phần đó có thể bị tính phí thêm một lần nữa.`,
      voice_bad_clip:s=>`Một phần giọng đọc từ ${s} không dùng được. Nếu thử lại, phần đó có thể bị tính phí thêm một lần nữa.`,
      paid_approval:s=>`${s} có thể tính phí khi đọc lời, và video này chưa được bạn đồng ý. Hãy đánh dấu đồng ý rồi thử lại, hoặc tạo video không giọng đọc.`,
      browser_missing:()=>'Để làm video cần có Microsoft Edge hoặc Google Chrome. Hãy cài một trong hai rồi thử lại.',browser_old:()=>'Trình duyệt quá cũ để làm video. Hãy cập nhật Microsoft Edge rồi thử lại.',
      browser_lacks_feature:()=>'Trình duyệt này không vẽ được video. Hãy cập nhật Microsoft Edge rồi thử lại.',
      text_does_not_fit:()=>'Có dòng chữ quá dài so với chỗ của nó nên chưa có video. Hãy viết kịch bản mới.',
      drawing_stopped:()=>'Việc vẽ video bị dừng giữa chừng. Hãy thử lại.',drawing_still:()=>'Có đoạn video đứng yên nên video chưa được lưu. Hãy thử lại.',
      drawing_wrong_length:()=>'Video có độ dài không đúng nên chưa được lưu. Hãy thử lại.',too_large:()=>'Tệp video quá lớn nên chưa được lưu. Hãy viết kịch bản mới để có video ngắn hơn.',
      ffmpeg_missing:()=>'Không cài được FFmpeg, công cụ ghép video. Hãy kiểm tra kết nối mạng rồi thử lại.',
      sound_bad:()=>'Phần tiếng của video chưa đạt nên video chưa được lưu. Hãy thử lại, hoặc tạo video không giọng đọc.',
      music_missing:()=>'Bản nhạc bạn chọn không còn nữa. Hãy tạo video khác và chọn lại nhạc.',music_bad:()=>'Không dùng được tệp nhạc này. Hãy tạo video khác và chọn bản nhạc khác.',
      storage:()=>'Không đọc hoặc lưu được tệp của bài này hay của video. Hãy kiểm tra ổ đĩa và chỗ trống rồi thử lại.',running:()=>'Video của bài này đang được làm. Hãy chờ xong, hoặc hủy nó trước.',
      ai_sign_in:()=>'Dịch vụ AI viết kịch bản không nhận đăng nhập hoặc khóa. Hãy kiểm tra trong Cài đặt rồi thử lại.',ai_missing:()=>'Dịch vụ AI viết kịch bản chưa sẵn sàng trên máy này. Hãy kiểm tra trong Cài đặt rồi thử lại.',
      ai_answer:()=>'AI trả lời không dùng được. Hãy thử lại.',ai_problem:()=>'Dịch vụ AI viết kịch bản đang gặp lỗi. Hãy thử lại sau.',ai_unavailable:()=>'Dịch vụ AI đã viết bài này hiện không dùng được. Hãy kiểm tra trong Cài đặt.',other:()=>'Chưa làm được video. Hãy thử lại.'}},
};
const VOICE_KEY='gemini_voice';
// The voice services, by their id in the settings and in a job: the name on the screen, the id of their key, the section of
// Settings where the key is entered, and the words of the links to it.
const SERVICES={gemini:{name:'Gemini',key:VOICE_KEY,place:'#settings/ai',setUp:'setUpVoice',open:'voiceSettings'},
  soniox:{name:'Soniox',key:'soniox',place:'#settings/ai',setUp:'setUpSoniox',open:'transcriptionSettings'}};
// Each key is a field of Services API Key, so the link also goes to that field (`data-key-place`, bindVideo).
function keyLink(link,id,kind){const service=SERVICES[id];link.setAttribute('href',service.place);link.textContent=videoWords()[service[kind]];
  link.dataset.keyPlace=service.key;}
const hasKey=id=>Boolean(state.settings?.credentials?.[SERVICES[id].key]?.configured);
// The yes for a page without a video: the English line that the start page has always had.
const PAGE_YES='I approve API requests for this page. Hosted providers may charge.';
const videoLanguage=()=>INTERFACE_LANGUAGE;
const videoWords=()=>VIDEO_TEXT[videoLanguage()];
// `info` is what this computer can do (GET /api/video): undefined before the answer, null when it could not be asked. `voice`
// is null until the person chooses: then the voice is on when a service is ready. `music` is null until the person chooses:
// then the app picks a track by the content ('auto'); '' is no music.
const video={info:undefined,format:'off',voice:null,music:null,tracks:[],own:null,rowKey:'',dialog:null,piece:null,status:null,token:0,seen:'',shown:null,open:new Map(),providers:{},provider:'',failedKey:'',stopping:'',lost:false};
const serviceName=info=>info?.voice?.service||'Gemini';
// Every id that is not Soniox is Gemini: a job from before there was a choice has none.
const knownService=id=>id==='soniox'?'soniox':'gemini';
const serviceId=info=>knownService(info?.voice?.id);
// A job keeps the service that its yes named; the settings can have changed since.
const jobService=id=>SERVICES[knownService(id)].name;
// A request for a voice names the service that the yes on the screen named; without a voice there is no yes to name one.
const voiceFields=(voice,id)=>voice?{voice,voice_service:id}:{voice};
const isVideoJob=job=>job.input?.kind==='video';
const runs=job=>Boolean(job)&&!terminal.has(job.state);

// The reason of a failure, in the person's words, by its code. The sentence of the engine is English, so it is shown only
// in English, and only for a code that has no words here. A scene that it names is kept.
const AI_CODES={authentication:'ai_sign_in',missing_dependency:'ai_missing',configuration:'ai_missing',budget:'ai_missing',invalid_output:'ai_answer',answer_too_large:'ai_answer',provider_failed:'ai_problem',processing_failed:'ai_problem',timeout:'ai_problem',temporary:'ai_problem',quota:'ai_problem',rate_limit:'ai_problem',quota_exhausted:'ai_problem',rate_limited:'ai_problem'};
function videoError(code,message='',service=serviceName(video.info)){
  const words=videoWords(),key=AI_CODES[code]||code;
  if(!code||!Object.hasOwn(words.errors,key))return videoLanguage()==='en'&&message?message:words.errors.other();
  const scene=String(message).match(/\bscene (\d+)\b/i);
  return words.errors[key](service)+(scene?words.scene(scene[1]):'');}
const isVideoCode=code=>Boolean(code)&&Object.hasOwn(VIDEO_TEXT.en.errors,code);

// Money. The text AI needs a yes when it is not a subscription tool; the voice needs one whatever the text AI is.
// A yes counts only for what its words named: when more is asked, the tick goes.
function videoAsks(provider,voice){return{text:!SUBSCRIPTION_PROVIDERS.includes(provider),voice};}
const asksKey=(asks,provider,service,more='')=>JSON.stringify([asks.text&&provider,asks.voice&&service,more]);
const pieceYes=(asks,service=serviceName(video.info))=>{const words=videoWords();return asks.voice?(asks.text?words.yesBoth:words.yesVoice)(service):words.yesText;};

// What this computer can do and whether a voice is set up. Asked again whenever the settings load and the start page opens.
// Every answer about the voice goes through `takeVideoInfo`, so that no line on the screen names an earlier service.
function takeVideoInfo(info){const before=JSON.stringify(video.info);video.info=info;
  if(!info?.available)video.format='off';
  if(JSON.stringify(info)!==before||!$('video-row').dataset.ready)paintVideo();$('video-row').dataset.ready='true';}
async function loadVideoInfo(){let info,list;try{info=await json('/api/video');}catch{info=null;}try{list=await json('/api/video/music');}catch{list=null;}
  const changed=takeMusic(list);takeVideoInfo(info);if(changed)paintVideo();}
// The music: the tracks of the app and the person's own file. Without the list a video has no music.
function takeMusic(list){const before=JSON.stringify([video.tracks,video.own]);video.tracks=list?.tracks||[];video.own=list?.own||null;
  return JSON.stringify([video.tracks,video.own])!==before;}
function musicId(choice){const auto=video.tracks.length?'auto':'';const known=choice===''||choice==='own'&&Boolean(video.own)||video.tracks.some(track=>track.id===choice);return known?choice:auto;}
const musicFields=id=>id?{music:id}:{};
function paintMusic(select,choice){const words=videoWords(),options=[...(video.tracks.length?[['auto',words.autoMusic]]:[]),...video.tracks.map(track=>[track.id,track.name]),...(video.own?[['own',words.ownMusic(video.own.name)]]:[]),['',words.noMusic]];
  const key=JSON.stringify(options);if(select.dataset.key!==key){select.replaceChildren(...options.map(([value,label])=>new Option(label,value)));select.dataset.key=key;}
  select.value=choice;}
// A file of the person takes the place of the one before, and is the choice of the place where it was picked.
async function keepMusic(input){const file=input.files[0];input.value='';if(!file)return;const words=videoWords(),dialog=input.closest('#video-dialog')?video.dialog:null;
  const form=new FormData();form.append('file',file);if(dialog)$('video-dialog-error').hidden=true;
  try{takeMusic(await json('/api/video/music',{method:'POST',body:form}));if(dialog)dialog.music='own';else video.music='own';paintVideo();}
  catch(error){const text=error.code==='music_bad'?words.uploadBad:error.code==='music_too_large'||error.status===413?words.uploadLarge:error.message;
    if(dialog){$('video-dialog-error').textContent=text;$('video-dialog-error').hidden=false;}else notice(text,true);}}
function paintVideo(){const words=videoWords();document.querySelectorAll('[data-vt]').forEach(item=>{item.textContent=words[item.dataset.vt];});$('video-close').setAttribute('aria-label',words.closePanel);document.querySelectorAll('[data-video-words]').forEach(item=>{item.lang=videoLanguage();});
  paintVideoRow();renderVoiceSettings();paintVideoPanel();if($('video-dialog').open)paintVideoDialog();}

// The start row. The choice is not a preference: it is sent beside them, and with Off nothing is sent at all.
const rowVoice=()=>video.format!=='off'&&Boolean(video.info?.voice?.ready)&&video.voice!==false;
const videoChoice=()=>video.format==='off'||!video.info?.available?null:{format:video.format,...voiceFields(rowVoice(),serviceId(video.info)),...musicFields(musicId(video.music))};
function paintVideoRow(){const info=video.info,can=Boolean(info?.available),chosen=video.format!=='off',ready=Boolean(info?.voice?.ready);
  document.querySelectorAll('[data-video-format]').forEach(button=>{button.setAttribute('aria-pressed',String(button.dataset.videoFormat===video.format));button.disabled=!can&&button.dataset.videoFormat!=='off';});
  // With no video there is no voice to choose: the choice keeps its place, not available.
  document.querySelectorAll('[data-video-voice]').forEach(button=>{button.setAttribute('aria-pressed',String(chosen&&(button.dataset.videoVoice==='on')===rowVoice()));button.disabled=!chosen||(!ready&&button.dataset.videoVoice==='on');});
  paintMusic($('video-music'),musicId(video.music));
  for(const item of [$('video-music'),$('video-row').querySelector('[data-music-pick]')])item.disabled=!chosen;
  paintVideoNote();
  const again=$('existing-video');if(again)again.hidden=!chosen;
  paidRow();paintEstimate();}
// The line under the choices is always there, and it keeps the room of its longest words with either voice service (data-room
// for Gemini, data-room-soniox), so that no choice moves what is under the row.
function paintVideoNote(){const words=videoWords(),info=video.info,chosen=video.format!=='off',ready=Boolean(info?.voice?.ready),service=serviceName(info);
  const why=info===undefined||info?.available?'':info===null?words.unavailable.unknown:words.unavailable[info.reason]||words.unavailable.other;
  const sound=Boolean(musicId(video.music)),silent=ready?(sound?words.rowMusic:words.rowSilent):(sound?words.rowNoVoiceMusic:words.rowNoVoice);
  $('video-row-hint').textContent=why||(!chosen?words.rowOff(state.output==='lecture'):rowVoice()?words.rowVoice(service):silent);
  $('video-row-setup').hidden=!chosen||ready;keyLink($('video-row-setup'),serviceId(info),'setUp');
  const room=id=>ready?words.rowVoice(SERVICES[id].name):`${words.rowNoVoiceMusic} ${words[SERVICES[id].setUp]}`;
  $('video-row-note').dataset.room=room('gemini');$('video-row-note').dataset.roomSoniox=room('soniox');}
function chooseVideo(format){video.format=format;paintVideoRow();}
// The line of the yes on the start page. Without a video it is the line of today.
function videoConsent(provider){const words=videoWords(),service=serviceName(video.info),asks=videoAsks(provider,rowVoice()),chosen=video.format!=='off';
  const key=asksKey(asks,provider,service,chosen);
  if(chosen&&key!==video.rowKey)$('new-paid').checked=false;video.rowKey=key;
  $('new-paid-row').hidden=!asks.text&&!asks.voice;$('new-paid-row').lang=chosen?videoLanguage():'en';
  $('new-paid-text').textContent=asks.voice?(asks.text?words.rowYesBoth:words.rowYesVoice)(service):chosen?words.rowYesText:PAGE_YES;}
// The voice never goes out on a yes that was not given: the page stops before the request and shows the line.
function videoYesMissing(){if(!videoAsks($('new-provider').value,rowVoice()).voice||$('new-paid').checked)return false;formError(videoWords().approveFirst(serviceName(video.info)));$('new-paid').focus();return true;}
function videoRowDone(){video.format='off';video.voice=null;video.music=null;paintVideoRow();}

// The dialog for a finished piece. It reads the state of the piece first: a script that no longer fits can only be replaced.
async function providerOf(id){const page=[...state.library,...(state.recent||[])].find(item=>item.id===id);if(page?.provider)return page.provider;
  if(!video.providers[id])try{video.providers[id]=(await json(`/api/generations/${id}/details`)).provider;}catch{return'';}return video.providers[id];}
// `service` is another voice service than the one of the settings (`otherService`); the dialog then names it and sends it.
// The music of the dialog is the one that is given, else the one of a saved video of this shape or of another.
async function openVideoDialog({piece,format='',voice=null,rewrite=false,from='reader',service='',music=null}){
  if($('video-dialog').open)return;const words=videoWords();let status;
  try{status=await json(`/api/generations/${piece}/video`);}catch(error){notice(error.message,true);return;}
  const provider=await providerOf(piece);if($('video-dialog').open)return;
  takeVideoInfo({available:status.available,reason:status.reason,browser:status.browser,voice:status.voice});
  if(!status.available){notice(words.unavailable[status.reason]||words.unavailable.other,true);return;}
  if(runs(status.job)){notice(words.errors.running(),true);return;}
  const missing=['upright','wide'].find(name=>!status.videos[name]);
  const earlier=status.videos[format||missing||'upright']||Object.values(status.videos)[0];
  const before=earlier?.music?.auto?'auto':earlier?.music?.id;
  video.dialog={piece,from,provider,service,music:music??before??null,saved:status.videos,outdated:status.script_outdated,rewrite:rewrite||status.script_outdated,key:'',sending:false};
  checkRadio('video-format',format||missing||'upright');checkRadio('video-voice',dialogVoice().ready&&voice!==false?'on':'off');
  $('video-dialog-paid').checked=false;$('video-dialog-error').hidden=true;paintVideoDialog();$('video-dialog').showModal();document.querySelector('input[name="video-format"]:checked').focus();}
// The voice service that the dialog speaks of, and whether it has its key.
function dialogVoice(){const id=video.dialog?.service||serviceId(video.info);return{id,name:SERVICES[id].name,ready:video.dialog?.service?hasKey(id):Boolean(video.info?.voice?.ready)};}
function paintVideoDialog(){const dialog=video.dialog,words=videoWords();if(!dialog)return;const {id,name:service,ready}=dialogVoice();
  if(!ready)checkRadio('video-voice','off');document.querySelector('input[name="video-voice"][value="on"]').disabled=!ready;
  const voice=radioValue('video-voice')==='on',asks=videoAsks(dialog.provider,voice),key=asksKey(asks,dialog.provider,service);
  $('video-dialog-title').textContent=dialog.rewrite?words.rewrite:words.make;$('video-dialog-lede').textContent=dialog.rewrite?words.rewriteLede:words.makeLede;
  $('video-dialog-warn').hidden=!dialog.rewrite;$('video-dialog-warn').textContent=dialog.rewrite?`${dialog.outdated?`${words.outdatedWarn} `:''}${words.rewriteWarn}`:'';
  paintMusic($('video-dialog-music'),musicId(dialog.music));
  $('video-voice-on-hint').textContent=words.voiceOnHint(service);$('video-dialog-setup').hidden=ready;keyLink($('video-dialog-setup').querySelector('a'),id,'setUp');
  $('video-dialog-note').hidden=dialog.rewrite||!dialog.saved[radioValue('video-format')];
  if(key!==dialog.key)$('video-dialog-paid').checked=false;dialog.key=key;
  $('video-dialog-paid-row').hidden=!asks.text&&!asks.voice;$('video-dialog-paid-text').textContent=pieceYes(asks,service);
  $('video-dialog-go').disabled=dialog.sending;$('video-dialog-go-text').textContent=dialog.rewrite?words.rewriteGo:words.create;}
// One request for a video. The answer is the job, which the lists take at once.
async function askVideo(piece,body){const {job}=await json(`/api/generations/${piece}/video`,{method:'POST',body:JSON.stringify({rewrite:false,...body})});state.jobs=[job,...state.jobs.filter(item=>item.id!==job.id)];return job;}
const videoProblem=(error,service)=>error.code||error.status===409?videoError(error.code||(videoLanguage()==='vi'?'ai_unavailable':''),error.message,service):error.message;
async function submitVideo(){const dialog=video.dialog,words=videoWords(),error=$('video-dialog-error');if(!dialog||dialog.sending)return;
  const voice=radioValue('video-voice')==='on',asks=videoAsks(dialog.provider,voice),yes=(asks.text||asks.voice)&&$('video-dialog-paid').checked;
  const say=text=>{error.textContent=text;error.hidden=false;};
  const service=dialogVoice();
  if((asks.text||asks.voice)&&!yes){say(asks.voice?words.yesFirstVoice(service.name):words.yesFirst);$('video-dialog-paid').focus();return;}
  dialog.sending=true;error.hidden=true;paintVideoDialog();
  try{const job=await askVideo(dialog.piece,{format:radioValue('video-format'),...voiceFields(voice,service.id),...musicFields(musicId(dialog.music)),paid_usage_approved:yes,rewrite:dialog.rewrite});$('video-dialog').close();
    if(dialog.from!=='reader'){state.selectedJob=job.id;if(dialog.from==='start'){videoRowDone();$('existing-result').hidden=true;}await refreshJobs();setView('jobs');}else if(state.readerId===dialog.piece){video.open.set(dialog.piece,true);await loadPieceVideo();$('video-panel').focus();}}
  catch(problem){say(videoProblem(problem,service.name));if(problem.code&&state.readerId===dialog.piece)loadPieceVideo();}
  finally{dialog.sending=false;if($('video-dialog').open)paintVideoDialog();}}

// The panel beside an open piece. Everything in it comes from GET /api/generations/{id}/video, so it is the same after a
// reload. `token` counts the questions: a late answer about an earlier piece is dropped.
const videoRank=['upright','wide'];
function openPieceVideo(){video.token+=1;Object.assign(video,{status:null,provider:'',shown:null,seen:'',failedKey:'',stopping:'',lost:false});$('video-panel-error').hidden=true;paintVideoPanel();loadPieceVideo();}
async function loadPieceVideo(){const id=state.readerId;if(!id)return;const token=++video.token,current=()=>token===video.token&&id===state.readerId;let status,provider='';
  try{status=await json(`/api/generations/${id}/video`);provider=await providerOf(id);}catch{if(current()&&!video.status){video.lost=true;paintVideoPanel();}return;}
  if(!current())return;const before=video.status?.job,job=status.job;
  video.status=status;video.provider=provider;video.lost=false;if(!runs(job))video.stopping='';else video.failedKey='';
  if(job?.state==='complete'&&runs(before)&&before.id===job.id){video.shown=job.format;notice(videoWords().ready);}
  paintVideoPanel();}
// The jobs come every few seconds (app.js poll). When the video job of the open piece changed, the panel asks again.
function followVideo(){if(!state.readerId||state.view!=='reader')return;const job=state.jobs.find(item=>isVideoJob(item)&&item.input.generation_id===state.readerId);
  const seen=job?JSON.stringify([job.id,job.state,job.progress,job.error]):'';if(seen===video.seen)return;video.seen=seen;loadPieceVideo();}

// What a video job does now, in words, and its bar when there is something to count.
function videoStep(job){const {step,message=''}=job.progress||{};if(step&&step!=='script')return Object.hasOwn(VIDEO_TEXT.en.steps,step)?step:'prepare';
  return /FFmpeg/.test(message)?'ffmpeg':!step||/^Getting ready/.test(message)?'prepare':'script';}
function videoLabel(job){const words=videoWords();return words.states[job.state]||(runs(job)?words.steps[videoStep(job)]:job.state);}
function videoMeter(job){if(job.state==='queued'||!runs(job))return null;const {frames,of,message=''}=job.progress||{},step=videoStep(job);
  if(step==='draw'&&of>0&&Number.isFinite(frames)){const value=Math.min(frames,of);return{value,max:of,text:videoWords().count(value.toLocaleString(videoLanguage()),of.toLocaleString(videoLanguage()))};}
  const share=step==='ffmpeg'&&message.match(/(\d+)\s*%/);return share?{value:Number(share[1]),max:100,text:`${share[1]} %`}:null;}
const videoNote=job=>job.state==='queued'?videoWords().waiting:job.state==='waiting_for_quota'?videoWords().waitingAi:'';
// Which ways out a failure has besides "Try again".
const canGoSilent=job=>job.voice&&/^(voice_|paid_approval$|sound_bad$)/.test(job.error?.code||'');
const needsVoiceSettings=job=>['voice_not_set_up','voice_key_refused'].includes(job.error?.code);
// A refusal by the voice service itself: its key, its limit or the account. Not voice_unknown and voice_bad_clip, where a
// part of the sound may have been paid for.
const serviceRefused=job=>job.state==='failed'&&/^voice_(limit(_short|_day)?|no_credit|not_allowed|key_refused|failed)$/.test(job.error?.code||'');
// The ways out where a new try, which keeps the service of its job, cannot be enough: the key of that service is gone, or the
// service refused. The other service, when it has a key, is then offered in the dialog, with a yes of its own.
function otherService(voice,id,refused){const made=knownService(id),other=made==='soniox'?'gemini':'soniox';return voice&&(refused||!hasKey(made))&&hasKey(other)?other:'';}

function clearPlayer(){const player=$('video-player');if(!player.hasAttribute('src'))return;player.pause();player.removeAttribute('src');player.load();}
function videoSize(bytes){return`${(bytes/1048576).toLocaleString(videoLanguage(),{maximumFractionDigits:bytes<10485760?1:0})} MB`;}
// The video stands aside while a saved page or deck is edited. `pageEdit` is of a script that loads after this one.
const videoAway=()=>Boolean(state.editing||(typeof pageEdit!=='undefined'&&pageEdit.on));
function paintVideoPanel(){const words=videoWords(),status=video.status,id=state.readerId,job=status?.job,running=runs(job),made=videoRank.filter(name=>status?.videos[name]);
  const has=made.length>0||Boolean(job),can=Boolean(status?.available),open=has&&(video.open.get(id)??true)&&!videoAway()&&!(typeof originalShown!=='undefined'&&originalShown());
  const why=video.lost?words.lost:status&&!can?words.unavailable[status.reason]||words.unavailable.other:'';
  // The action in the bar: it makes the first video, and then it opens and closes the panel.
  const action=$('reader-video');action.hidden=videoAway();action.lang=videoLanguage();$('reader-video-text').textContent=has?words.name:words.make;$('reader-video-why').textContent=has?'':why;
  const put=(name,value)=>value===null?action.removeAttribute(name):action.setAttribute(name,value);
  put('aria-expanded',has?String(open):null);put('aria-controls',has?'video-panel':null);put('aria-haspopup',has?null:'dialog');put('aria-disabled',has||can?null:'true');
  $('video-panel').hidden=!open;$('reader-body').classList.toggle('with-video',open);
  if(!open)$('video-player').pause();if(!status){$('video-job-voice').hidden=true;clearPlayer();return;}
  $('video-why').hidden=can;$('video-why').textContent=why;
  // Work under way.
  $('video-progress').hidden=!running;
  if(running){const meter=videoMeter(job),bar=$('video-meter');setText('video-step',videoLabel(job));$('video-step-note').textContent=videoNote(job);$('video-step-note').hidden=!videoNote(job);
    bar.hidden=$('video-count').hidden=!meter;if(meter){bar.max=meter.max;bar.value=meter.value;bar.setAttribute('aria-label',videoLabel(job));$('video-count').textContent=meter.text;}
    $('video-stop').disabled=video.stopping===job.id;$('video-stop-text').textContent=video.stopping===job.id?words.stopping:words.stop;}
  // A failure. It stands beside a saved video and never takes its place.
  const failed=job?.state==='failed',stopped=job?.state==='cancelled'&&!made.length;$('video-failure').hidden=!failed&&!stopped;
  const reads=job?jobService(job.voice_service):'';
  $('video-job-voice').hidden=!job?.voice||!(running||failed||stopped);$('video-job-voice').textContent=job?.voice?words.readBy(reads):'';
  if(failed||stopped){const asks=videoAsks(video.provider,job.voice),key=asksKey(asks,video.provider,reads,job.id);if(key!==video.failedKey)$('video-again-paid').checked=false;video.failedKey=key;
    $('video-failure-title').textContent=failed?words.failed:words.cancelled;$('video-failure-text').hidden=!failed;$('video-failure-text').textContent=failed?videoError(job.error?.code,job.error?.message,reads):'';$('video-failure-safe').hidden=!failed;
    $('video-again-paid-row').hidden=!asks.text&&!asks.voice;$('video-again-paid-text').textContent=pieceYes(asks,reads);$('video-silent').hidden=!canGoSilent(job);$('video-voice-settings').hidden=!needsVoiceSettings(job);keyLink($('video-voice-settings'),knownService(job.voice_service),'open');
    const other=otherService(job.voice,job.voice_service,serviceRefused(job));$('video-other').hidden=!other;$('video-other').textContent=other?words.useService(SERVICES[other].name):'';}
  // The player.
  const shown=made.includes(video.shown)?video.shown:made.slice().sort((a,b)=>String(status.videos[b].made_at).localeCompare(String(status.videos[a].made_at)))[0],player=$('video-player');
  $('video-ready').hidden=!shown;
  if(shown){const item=status.videos[shown],shape=words[shown];video.shown=shown;if(player.getAttribute('src')!==item.url)player.src=item.url;
    player.className=shown;player.setAttribute('aria-label',words.player($('reader-title').textContent,shape));
    $('video-shapes').hidden=made.length<2;$('video-shapes').setAttribute('aria-label',words.shapes);document.querySelectorAll('[data-video-show]').forEach(tab=>tab.setAttribute('aria-pressed',String(tab.dataset.videoShow===shown)));
    const seconds=Math.round(item.seconds);$('video-facts').textContent=`${made.length<2?`${shape} · `:''}${words.facts(words.minutes(Math.floor(seconds/60),seconds%60),item.voice,videoSize(item.bytes),job?.state==='complete'&&job.format===shown?reads:'',item.music?words.musicFact(item.music.name,item.music.auto):'')}`;
    $('video-credit').hidden=!item.music?.credit;setText('video-credit-text',item.music?.credit||'');
    $('video-save').href=`${item.url}${item.url.includes('?')?'&':'?'}download=1`;}
  else clearPlayer();
  // What can be made next. A saved script that no longer fits leaves only the new script.
  const old=status.script_outdated,silentOnly=made.length>0&&made.every(name=>!status.videos[name].voice);
  $('video-outdated').hidden=!old||running;$('video-more').hidden=running;
  $('video-add-voice').hidden=!silentOnly||old;$('video-another').hidden=old||failed&&!made.length&&!/^music_/.test(job.error?.code||'');$('video-another').textContent=made.length?words.another:words.make;$('video-rewrite').hidden=!status.script&&!old;$('video-rewrite').classList.toggle('secondary',old);$('video-rewrite').classList.toggle('quiet',!old);
  ['video-add-voice','video-another','video-rewrite'].forEach(name=>{$(name).disabled=!can;});}
// A live region is written only when its words change, so that a screen reader does not repeat them.
function setText(id,text){if($(id).textContent!==text)$(id).textContent=text;}

// "Try again" and "Make without voice", from the panel and from Processing. The yes is asked again each time.
async function tryVideoAgain(job,voice,service,provider,tick,error){const words=videoWords(),asks=videoAsks(provider,voice),needed=asks.text||asks.voice,yes=needed&&tick.checked;error.hidden=true;
  if(needed&&!yes){error.textContent=asks.voice?words.yesFirstVoice(jobService(service)):words.yesFirst;error.hidden=false;tick.focus();return;}
  // One yes is for one request: the tick goes with it, so a try that fails at once is not followed by another on the same yes.
  tick.checked=false;
  try{const next=await json(`/api/jobs/${job}/retry`,{method:'POST',body:JSON.stringify({paid_usage_approved:yes,...(voice?{voice_service:knownService(service)}:{})})});state.jobs=[next,...state.jobs.filter(item=>item.id!==next.id)];await afterVideoRequest(next.id);}
  catch(problem){error.textContent=videoProblem(problem,jobService(service));error.hidden=false;}}
async function makeSilent(piece,format,music,provider,error,from){error.hidden=true;if(videoAsks(provider,false).text){await openVideoDialog({piece,format,voice:false,music,from});return;}
  try{const job=await askVideo(piece,{format,voice:false,...musicFields(music),paid_usage_approved:false});await afterVideoRequest(job.id);}catch(problem){error.textContent=videoProblem(problem);error.hidden=false;}}
async function afterVideoRequest(job){if(state.view==='jobs'){state.selectedJob=job;await refreshJobs();renderJob();}else await loadPieceVideo();}

// The video job in Processing: its own words and its own stops. There is no transcript to recover and no AI to choose.
function videoRoute(job){const words=videoWords(),names=['script',...(job.input.voice?['voice']:[]),'draw','save','ready'],done=job.state==='complete',code=job.error?.code||'',ended=['failed','cancelled'].includes(job.state);
  // An ended job no longer says its step; the reason tells which one it was.
  const step=job.state!=='failed'?job.progress?.step:/^(voice_|paid_approval$)/.test(code)?'voice':/^(drawing_|browser_|text_does)/.test(code)?'draw':/^(sound_bad|too_large|storage)$/.test(code)?'save':'script';
  const stage=done?names.length-1:Math.max(0,names.indexOf(step)),left=names.length-1-stage;
  const [tone,text]=done?['arrived',words.pill.complete]:job.state==='failed'?['stopped',words.pill.failed]:words.pill[job.state]?[job.state==='queued'?'':'idle',words.pill[job.state]]:['',words.left(left)];
  return drawRoute(names.map(name=>words.stops[name]),stage,{done,holding:ended||job.state==='queued',tone,text});}
function videoJobMarkup(job){const words=videoWords(),input=job.input,piece=job.generation_id||input.generation_id,service=jobService(input.voice_service),ended=['failed','cancelled'].includes(job.state),view={voice:input.voice,error:job.error};
  const meter=videoMeter(job),note=videoNote(job),asks=videoAsks(input.preferences?.provider,input.voice),other=otherService(input.voice,input.voice_service,serviceRefused(job));
  const openPiece=tone=>`<button type="button" class="button ${tone}" data-open="${escapeHTML(piece)}" data-deck="${input.preferences?.output_format==='lecture'}">${escapeHTML(words.open)}${icon('arrow-right')}</button>`;
  let content=`<h2>${escapeHTML(jobTitle(job))}</h2><div lang="${videoLanguage()}"><p class="job-source">${escapeHTML(words.jobKind(words[input.format],input.voice,service))}</p><div class="job-stage">${videoRoute(job)}<strong>${escapeHTML(videoLabel(job))}</strong>${note?`<p>${escapeHTML(note)}</p>`:''}${job.state==='complete'?`<p>${escapeHTML(words.ready)}</p>`:''}${meter?`<progress class="video-meter" max="${meter.max}" value="${meter.value}" aria-label="${escapeHTML(videoLabel(job))}"></progress><p class="progress-units">${escapeHTML(meter.text)}</p>`:''}</div>`;
  if(job.state==='failed')content+=`<div class="form-error">${escapeHTML(videoError(job.error?.code,job.error?.message,service))}</div><p class="hint">${escapeHTML(words.pieceSafe)}</p>`;
  if(job.state==='cancelled')content+=`<div class="callout"><p>${escapeHTML(words.cancelled)}</p></div>`;
  if(ended)content+=`${asks.text||asks.voice?`<label class="check"><input id="video-job-paid" type="checkbox"><span>${escapeHTML(pieceYes(asks,service))}</span></label>`:'<input id="video-job-paid" type="checkbox" hidden>'}<p id="video-job-error" class="form-error" role="alert" hidden></p><div class="button-row section-gap"><button type="button" class="button primary" data-video-again>${icon('refresh')}${escapeHTML(words.again)}</button>${canGoSilent(view)?`<button type="button" class="button secondary" data-video-silent>${escapeHTML(words.silent)}</button>`:''}${other?`<button type="button" class="button secondary" data-video-other aria-haspopup="dialog">${escapeHTML(words.useService(SERVICES[other].name))}</button>`:''}${needsVoiceSettings(view)?`<a class="button quiet" href="${SERVICES[knownService(input.voice_service)].place}" data-key-place="${SERVICES[knownService(input.voice_service)].key}">${escapeHTML(words[SERVICES[knownService(input.voice_service)].open])}</a>`:''}</div>`;
  if(job.state==='complete')content+=`<div class="button-row">${openPiece('primary')}</div>`;
  if(runs(job))content+=`<div class="button-row section-gap"><button type="button" class="button quiet" data-cancel="${job.id}">${icon('close')}${escapeHTML(words.stop)}</button></div>`;
  if(job.error?.diagnostics)content+=`<details class="advanced"><summary>${escapeHTML(words.details)}</summary><pre class="diagnostic-log">${escapeHTML(JSON.stringify(job.error.diagnostics,null,2))}</pre></details>`;
  return`${content}</div>`;}

// Settings: the Voice section. The Gemini key goes the way of the other service keys (the form with its provider id); Soniox
// has no field here, because its key is the one of the transcription. The words are set here, and no key is ever shown. What
// is sent and what it costs are said of the service that is chosen on the screen, saved or not.
function keyStatus(badge,set){const words=videoWords();$(badge).textContent=set?words.keySet:words.keyNone;$(badge).classList.toggle('ok',set);}
function renderVoiceSettings(){if(!state.settings)return;const words=videoWords(),service=SERVICES[radioValue('settings-voice-service')||'gemini'].name,key=state.settings.credentials?.[VOICE_KEY]||{},set=hasKey('gemini');
  $('voice-key-label').textContent=words.keyLabel(SERVICES.gemini.name);keyStatus(`${VOICE_KEY}-status`,set);
  // A service is chosen only once its key is saved; the one chosen now stays, so that the list shows what is saved.
  for(const radio of document.querySelectorAll('input[name="settings-voice-service"]')){const has=hasKey(radio.value);radio.disabled=!has&&!radio.checked;
    radio.parentElement.querySelector('small').textContent=has?words[`${radio.value}Hint`]:words.needsKey;}
  // A key from a variable of this computer is named, never shown. GEMINI_API_KEY stands behind a saved key; every other
  // variable goes before it (AC-V36). With such a key in use there is no saved key to replace or to remove.
  const variable=set&&key.source==='environment'?key.variable||'GEMINI_VOICE_API_KEY':'',replaces=set&&!variable;
  $('voice-key-source').hidden=!variable;$('voice-key-source').textContent=variable?`${words.keyFromVariable(variable)} ${variable==='GEMINI_API_KEY'?words.savedGoesFirst:words.variableGoesFirst}`:'';
  $(`${VOICE_KEY}-key`).placeholder=replaces?words.keyReplacePlaceholder:words.keyPlaceholder;$('voice-key-save').textContent=replaces?words.replaceKey:words.saveKey;$('voice-key-remove').hidden=!replaces;
  $('voice-sent').textContent=words.sent(service);$('voice-charge').textContent=words.charge(service);}

function bindVideo(){
  $('settings-voice').addEventListener('change',renderVoiceSettings);
  // A link to a key in another section of Settings also goes to the field of that key.
  document.addEventListener('click',event=>{const link=event.target.closest('a[data-key-place]');if(!link)return;event.preventDefault();if($('video-dialog').open)$('video-dialog').close();
    history.pushState(null,'',link.getAttribute('href'));setView(link.getAttribute('href').slice(1),false);$(`${link.dataset.keyPlace}-key`).focus();});
  $('video-row').addEventListener('click',event=>{const button=event.target.closest('button');if(!button)return;if(button.dataset.videoFormat)chooseVideo(button.dataset.videoFormat);else if(button.dataset.videoVoice){video.voice=button.dataset.videoVoice==='on';paintVideoRow();}});
  $('video-music').addEventListener('change',()=>{video.music=$('video-music').value;paintVideoRow();});
  // Before the listener of the form, which paints the dialog from the choice.
  $('video-dialog-music').addEventListener('change',()=>{if(video.dialog)video.dialog.music=$('video-dialog-music').value;});
  document.querySelectorAll('[data-music-pick]').forEach(button=>button.addEventListener('click',()=>button.parentElement.querySelector('.video-music-file').click()));
  document.querySelectorAll('.video-music-file').forEach(input=>input.addEventListener('change',()=>keepMusic(input)));
  $('video-credit-copy').addEventListener('click',async()=>{try{await navigator.clipboard.writeText($('video-credit-text').textContent);notice(videoWords().copied);}catch(error){notice(error.message,true);}});
  $('video-dialog-form').addEventListener('submit',event=>{event.preventDefault();submitVideo();});
  $('video-dialog-form').addEventListener('change',paintVideoDialog);
  $('video-dialog-cancel').addEventListener('click',()=>$('video-dialog').close());
  $('reader-video').addEventListener('click',async()=>{const id=state.readerId,has=$('reader-video').hasAttribute('aria-expanded');
    if(has){video.open.set(id,$('video-panel').hidden);paintVideoPanel();return;}if(!video.status){if(video.lost){notice(videoWords().lost,true);await loadPieceVideo();}return;}
    if(!video.status.available){notice($('reader-video-why').textContent,true);return;}await openVideoDialog({piece:id});});
  $('video-close').addEventListener('click',()=>{video.open.set(state.readerId,false);paintVideoPanel();$('reader-video').focus();});
  $('video-shapes').addEventListener('click',event=>{const tab=event.target.closest('[data-video-show]');if(tab){video.shown=tab.dataset.videoShow;paintVideoPanel();}});
  $('video-stop').addEventListener('click',async()=>{const job=video.status?.job;if(!job)return;video.stopping=job.id;paintVideoPanel();try{await json(`/api/jobs/${job.id}/cancel`,{method:'POST',body:'{}'});}catch(error){notice(error.message,true);}video.stopping='';await loadPieceVideo();});
  const panelJob=()=>video.status?.job,panelError=$('video-panel-error');
  $('video-again').addEventListener('click',()=>{const job=panelJob();if(job)tryVideoAgain(job.id,job.voice,job.voice_service,video.provider,$('video-again-paid'),panelError);});
  $('video-silent').addEventListener('click',()=>{const job=panelJob();if(job)makeSilent(state.readerId,job.format,job.music||'',video.provider,panelError,'reader');});
  $('video-add-voice').addEventListener('click',()=>openVideoDialog({piece:state.readerId,format:video.shown}));
  $('video-other').addEventListener('click',()=>{const job=panelJob();if(job)openVideoDialog({piece:state.readerId,format:job.format,voice:true,music:job.music||'',service:otherService(job.voice,job.voice_service,serviceRefused(job))});});
  $('video-another').addEventListener('click',()=>openVideoDialog({piece:state.readerId}));
  $('video-rewrite').addEventListener('click',()=>openVideoDialog({piece:state.readerId,format:video.shown||'',rewrite:true}));
  $('video-player').addEventListener('error',()=>{if($('video-player').hasAttribute('src')&&!$('view-reader').hidden)notice(videoWords().lost,true);});
  $('job-detail').addEventListener('click',event=>{const button=event.target.closest('[data-video-again],[data-video-silent],[data-video-other]'),job=button&&state.jobs.find(item=>item.id===state.selectedJob);if(!job)return;const provider=job.input.preferences?.provider;
    if('videoOther' in button.dataset)openVideoDialog({piece:job.input.generation_id,format:job.input.format,voice:true,from:'jobs',music:job.input.music||'',service:otherService(job.input.voice,job.input.voice_service,serviceRefused(job))});
    else if('videoAgain' in button.dataset)tryVideoAgain(job.id,job.input.voice,job.input.voice_service,provider,$('video-job-paid'),$('video-job-error'));else makeSilent(job.input.generation_id,job.input.format,job.input.music||'',provider,$('video-job-error'),'jobs');});
  $('video-dialog-setup').querySelector('a').addEventListener('click',()=>$('video-dialog').close());
}
