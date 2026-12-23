/* The summary video (change summary-video): the row on the start page, the dialog for a finished piece, the panel beside an
   open piece (progress, failure, player), the video job in Processing and the Voice section of Settings. app.js loads after
   this file and calls it; the listeners are set by bindVideo(). */
'use strict';
// The words follow the language of the Settings, like the picture reading card. One entry for each language: a word that is
// missing in one of them is a fault (summary-video-piece.spec.js compares the two).
const VIDEO_TEXT={
  en:{name:'Summary video',off:'Off',upright:'Upright 9:16',wide:'Wide 16:9',voice:'Voice',on:'On',voiceOff:'Off',
    // The start row.
    rowVoice:s=>`${s} reads the words aloud and can charge for it. Only the words to say are sent.`,rowSilent:'The video has no sound. You can add the voice later.',
    rowNoVoice:'No voice service is set up, so the video has no sound.',setUpVoice:'Set up the voice in Settings',
    estimate:' · summary video included',approveFirst:s=>`Give your approval for ${s} first, or turn the voice off.`,
    rowYesText:'I approve API requests for this page and its summary video. Hosted providers may charge.',
    rowYesVoice:s=>`I approve that ${s} reads the summary video aloud. ${s} can charge for it.`,
    rowYesBoth:s=>`I approve API requests for this page and its summary video, and that ${s} reads the video aloud. Hosted providers and ${s} can charge.`,
    unavailable:{browser_missing:'Install Microsoft Edge or Google Chrome to make a video.',browser_old:'Update Microsoft Edge to make a video.',browser_lacks_feature:'Update Microsoft Edge to make a video.',other:'This computer cannot make a video now.',unknown:'The app could not check whether this computer can make a video. Open this page again.'},
    // The dialog and the actions of a piece.
    make:'Make summary video',makeLede:'A short video of the main ideas, about a minute long. The piece itself does not change.',shape:'Shape',
    uprightHint:'for a phone',wideHint:'for a computer or a TV',voiceOnHint:s=>`${s} reads the words aloud`,voiceOffHint:'no sound',
    replaces:'The new video replaces the saved one of this shape.',create:'Create video',cancel:'Cancel',
    rewrite:'Write a new script',rewriteLede:'The AI writes the words of the video again.',
    rewriteWarn:'When the new script is ready, it replaces the saved script, the voice recordings and all videos of this piece. This cannot be undone.',rewriteGo:'Replace and create video',
    outdatedWarn:'This piece changed after its script was written, so the saved script cannot be used.',
    yesText:'I approve API requests for this video. Hosted providers may charge.',
    yesVoice:s=>`I approve that ${s} reads this video aloud. ${s} can charge for it.`,
    yesBoth:s=>`I approve API requests for this video, and that ${s} reads it aloud. Hosted providers and ${s} can charge.`,
    yesFirst:'Give your approval first.',yesFirstVoice:s=>`Give your approval for ${s} first, or make the video without voice.`,
    // The panel.
    player:(title,shape)=>`Summary video: ${title}, ${shape}`,shapes:'Shape of the video',save:'Save video',another:'Make another video',addVoice:'Add voice',
    facts:(time,voice,size)=>`${time} · ${voice?'with voice':'no voice'} · ${size}`,minutes:(m,s)=>m?`${m} min ${s} s`:`${s} s`,
    waiting:'Waiting for the work before it',waitingAi:'The AI asked to wait. The video goes on by itself.',stop:'Cancel video',stopping:'Stopping…',
    closeNote:'You can close this piece. The video goes on.',failed:'Video failed',again:'Try again',silent:'Make without voice',voiceSettings:'Open the voice settings',
    ready:'The summary video is ready.',cancelled:'The video was cancelled.',lost:'The video could not be loaded. Open the piece again.',
    steps:{prepare:'Getting ready',ffmpeg:'Installing FFmpeg',script:'Writing and checking the script',voice:'Reading aloud',draw:'Drawing',save:'Saving'},
    // The job in Processing.
    states:{queued:'Waiting',waiting_for_quota:'Waiting to try again',complete:'Video ready',failed:'Video failed',cancelled:'Cancelled'},
    stops:{script:'Script',voice:'Voice',draw:'Drawing',save:'Saving',ready:'Ready'},left:n=>`${n} ${n===1?'stop':'stops'} left`,pill:{queued:'Starting soon',complete:'Arrived · ready to watch',failed:'Stopped',cancelled:'Cancelled',waiting_for_quota:'Paused · goes on later'},
    jobKind:(shape,voice)=>`Summary video · ${shape} · ${voice?'with voice':'no voice'}`,withVideo:shape=>`with a summary video, ${shape}`,open:'Open the piece with its video',pieceSafe:'The piece itself is complete and did not change.',details:'Technical details',
    // Settings.
    settingsLede:'A summary video can be read aloud. Set up the voice service here. You turn the voice on or off for each video.',
    keyLabel:s=>`${s} API key`,keySet:'Key available',keyNone:'No key',keyPlaceholder:'Enter a key to save it',keyReplacePlaceholder:'Enter a new key to replace the saved one',saveKey:'Save key',replaceKey:'Replace key',removeKey:'Remove saved key',
    keyHint:'The key stays in the credential store of this computer. It is never shown again.',
    sent:s=>`Only the words to say and the name of the voice go to ${s}. The source and the page are not sent.`,
    charge:s=>`${s} can charge your account for each video that it reads. Distill asks you before each one.`,
    chargeStanding:s=>`${s} can charge your account for each video that it reads. API requests without approval are allowed under Defaults, so Distill does not ask first.`,
    keySaved:'The key for the voice is saved.',keyRemoved:'The key for the voice is removed.',keyEmpty:'Enter a key first.',keyFailed:'The key could not be saved. Try again.',
    scene:n=>` (Scene ${n})`,
    errors:{cancelled:()=>'The video was cancelled.',too_few_ideas:()=>'This piece has too few ideas for a summary video. A video needs at least four.',
      script_refused:()=>'The script did not match this piece, so no video was made. Try again, or write a new script.',
      voice_not_set_up:()=>'No key for the voice service is saved. Set up the voice in Settings, or make the video without voice.',
      voice_key_refused:s=>`${s} did not accept the key. Replace the key in Settings, then try again.`,
      voice_limit:s=>`${s} says that a limit of your account is reached. Wait or check your account, then try again.`,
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
      storage:()=>'The video could not be saved. Check the free space on the disk, then try again.',running:()=>'A video of this piece is already being made. Wait for it, or cancel it first.',
      ai_sign_in:()=>'The AI that writes the script did not accept the sign-in or the key. Check it in Settings, then try again.',ai_missing:()=>'The AI that writes the script is not ready on this computer. Check it in Settings, then try again.',
      ai_answer:()=>'The AI gave an answer that the app cannot use. Try again.',ai_problem:()=>'The AI that writes the script had a problem. Try again later.',ai_unavailable:()=>'The AI that wrote this piece cannot be used now. Check it in Settings.',other:()=>'The video could not be made. Try again.'}},
  vi:{name:'Video tóm tắt',off:'Tắt',upright:'Dọc 9:16',wide:'Ngang 16:9',voice:'Giọng đọc',on:'Bật',voiceOff:'Tắt',
    rowVoice:s=>`${s} đọc lời trong video và có thể tính phí. Chỉ lời cần đọc được gửi đi.`,rowSilent:'Video không có tiếng. Bạn có thể thêm giọng đọc sau.',
    rowNoVoice:'Chưa cài dịch vụ giọng đọc nên video không có tiếng.',setUpVoice:'Cài giọng đọc trong Cài đặt',
    estimate:' · có kèm video tóm tắt',approveFirst:s=>`Hãy đánh dấu đồng ý dùng ${s} trước, hoặc tắt giọng đọc.`,
    rowYesText:'Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho bài này và video tóm tắt. Dịch vụ có thể tính phí.',
    rowYesVoice:s=>`Tôi đồng ý để ${s} đọc lời cho video tóm tắt. ${s} có thể tính phí.`,
    rowYesBoth:s=>`Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho bài này và video tóm tắt, và để ${s} đọc lời cho video. Dịch vụ AI và ${s} đều có thể tính phí.`,
    unavailable:{browser_missing:'Hãy cài Microsoft Edge hoặc Google Chrome để làm video.',browser_old:'Hãy cập nhật Microsoft Edge để làm video.',browser_lacks_feature:'Hãy cập nhật Microsoft Edge để làm video.',other:'Máy tính này hiện chưa làm được video.',unknown:'Chưa kiểm tra được máy tính này có làm được video không. Hãy mở lại trang này.'},
    make:'Tạo video tóm tắt',makeLede:'Một video ngắn về các ý chính, dài khoảng một phút. Bài của bạn không thay đổi.',shape:'Khung hình',
    uprightHint:'cho điện thoại',wideHint:'cho máy tính hoặc TV',voiceOnHint:s=>`${s} đọc lời trong video`,voiceOffHint:'không có tiếng',
    replaces:'Video mới sẽ thay video đã lưu cùng khung hình.',create:'Tạo video',cancel:'Hủy',
    rewrite:'Viết kịch bản mới',rewriteLede:'AI sẽ viết lại lời của video.',
    rewriteWarn:'Khi kịch bản mới viết xong, nó thay kịch bản đã lưu, các đoạn giọng đọc và mọi video của bài này. Không thể hoàn tác.',rewriteGo:'Thay và tạo video',
    outdatedWarn:'Bài này đã thay đổi sau khi viết kịch bản, nên không dùng được kịch bản đã lưu.',
    yesText:'Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho video này. Dịch vụ có thể tính phí.',
    yesVoice:s=>`Tôi đồng ý để ${s} đọc lời cho video này. ${s} có thể tính phí.`,
    yesBoth:s=>`Tôi đồng ý gửi yêu cầu tới dịch vụ AI cho video này, và để ${s} đọc lời. Dịch vụ AI và ${s} đều có thể tính phí.`,
    yesFirst:'Hãy đánh dấu đồng ý trước.',yesFirstVoice:s=>`Hãy đánh dấu đồng ý dùng ${s} trước, hoặc tạo video không có giọng đọc.`,
    player:(title,shape)=>`Video tóm tắt: ${title}, ${shape}`,shapes:'Khung hình của video',save:'Lưu video',another:'Tạo video khác',addVoice:'Thêm giọng đọc',
    facts:(time,voice,size)=>`${time} · ${voice?'có giọng đọc':'không có giọng đọc'} · ${size}`,minutes:(m,s)=>m?`${m} phút ${s} giây`:`${s} giây`,
    waiting:'Đang chờ việc trước xong',waitingAi:'Dịch vụ AI yêu cầu chờ. Video sẽ tự chạy tiếp.',stop:'Hủy video',stopping:'Đang dừng…',
    closeNote:'Bạn có thể đóng bài này. Video vẫn được làm tiếp.',failed:'Chưa làm được video',again:'Thử lại',silent:'Tạo video không giọng đọc',voiceSettings:'Mở cài đặt giọng đọc',
    ready:'Video tóm tắt đã xong.',cancelled:'Đã hủy video.',lost:'Không tải được video. Hãy mở lại bài.',
    steps:{prepare:'Đang chuẩn bị',ffmpeg:'Đang cài FFmpeg',script:'Đang viết và kiểm tra kịch bản',voice:'Đang đọc lời',draw:'Đang vẽ hình',save:'Đang lưu'},
    states:{queued:'Đang chờ',waiting_for_quota:'Chờ để thử lại',complete:'Đã có video',failed:'Chưa làm được video',cancelled:'Đã hủy'},
    stops:{script:'Kịch bản',voice:'Giọng đọc',draw:'Vẽ hình',save:'Lưu',ready:'Xong'},left:n=>`Còn ${n} chặng`,pill:{queued:'Sắp bắt đầu',complete:'Đã xong · có thể xem',failed:'Đã dừng',cancelled:'Đã hủy',waiting_for_quota:'Tạm dừng · sẽ chạy tiếp'},
    jobKind:(shape,voice)=>`Video tóm tắt · ${shape} · ${voice?'có giọng đọc':'không có giọng đọc'}`,withVideo:shape=>`kèm video tóm tắt, ${shape}`,open:'Mở bài có video',pieceSafe:'Bài của bạn đã hoàn tất và không thay đổi.',details:'Chi tiết kỹ thuật',
    settingsLede:'Video tóm tắt có thể có giọng đọc. Hãy cài dịch vụ giọng đọc ở đây. Bạn bật hoặc tắt giọng đọc cho từng video.',
    keyLabel:s=>`Khóa API của ${s}`,keySet:'Đã có khóa',keyNone:'Chưa có khóa',keyPlaceholder:'Nhập khóa để lưu',keyReplacePlaceholder:'Nhập khóa mới để thay khóa đã lưu',saveKey:'Lưu khóa',replaceKey:'Thay khóa',removeKey:'Xóa khóa đã lưu',
    keyHint:'Khóa nằm trong kho mật khẩu của máy tính này và không bao giờ được hiện lại.',
    sent:s=>`Chỉ lời cần đọc và tên giọng đọc được gửi tới ${s}. Nguồn và bài của bạn không được gửi đi.`,
    charge:s=>`${s} có thể tính phí vào tài khoản của bạn cho mỗi video có giọng đọc. Distill hỏi bạn trước mỗi lần.`,
    chargeStanding:s=>`${s} có thể tính phí vào tài khoản của bạn cho mỗi video có giọng đọc. Bạn đã cho phép gửi yêu cầu có phí mà không cần hỏi (mục Defaults), nên Distill không hỏi trước.`,
    keySaved:'Đã lưu khóa giọng đọc.',keyRemoved:'Đã xóa khóa giọng đọc.',keyEmpty:'Hãy nhập khóa trước.',keyFailed:'Không lưu được khóa. Hãy thử lại.',
    scene:n=>` (Cảnh ${n})`,
    errors:{cancelled:()=>'Đã hủy video.',too_few_ideas:()=>'Bài này có quá ít ý để làm video tóm tắt. Video cần ít nhất bốn ý.',
      script_refused:()=>'Kịch bản không khớp với bài này nên chưa có video. Hãy thử lại, hoặc viết kịch bản mới.',
      voice_not_set_up:()=>'Chưa lưu khóa của dịch vụ giọng đọc. Hãy cài giọng đọc trong Cài đặt, hoặc tạo video không giọng đọc.',
      voice_key_refused:s=>`${s} không nhận khóa này. Hãy thay khóa trong Cài đặt rồi thử lại.`,
      voice_limit:s=>`${s} báo tài khoản của bạn đã tới giới hạn. Hãy chờ hoặc kiểm tra tài khoản rồi thử lại.`,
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
      storage:()=>'Không lưu được video. Hãy kiểm tra chỗ trống trên ổ đĩa rồi thử lại.',running:()=>'Video của bài này đang được làm. Hãy chờ xong, hoặc hủy nó trước.',
      ai_sign_in:()=>'Dịch vụ AI viết kịch bản không nhận đăng nhập hoặc khóa. Hãy kiểm tra trong Cài đặt rồi thử lại.',ai_missing:()=>'Dịch vụ AI viết kịch bản chưa sẵn sàng trên máy này. Hãy kiểm tra trong Cài đặt rồi thử lại.',
      ai_answer:()=>'AI trả lời không dùng được. Hãy thử lại.',ai_problem:()=>'Dịch vụ AI viết kịch bản đang gặp lỗi. Hãy thử lại sau.',ai_unavailable:()=>'Dịch vụ AI đã viết bài này hiện không dùng được. Hãy kiểm tra trong Cài đặt.',other:()=>'Chưa làm được video. Hãy thử lại.'}},
};
const VOICE_KEY='gemini_voice';
// The yes for a page without a video: the English line that the start page has always had.
const PAGE_YES='I approve API requests for this page. Hosted providers may charge.';
const videoLanguage=()=>state.settings?.preferences?.language==='en'?'en':'vi';
const videoWords=()=>VIDEO_TEXT[videoLanguage()];
// `info` is what this computer can do (GET /api/video): undefined before the answer, null when it could not be asked. `voice`
// is null until the person chooses: then the voice is on when a service is ready.
const video={info:undefined,format:'off',voice:null,rowKey:'',dialog:null,piece:null,status:null,token:0,loading:'',seen:'',shown:null,open:new Map(),providers:{},failedKey:'',stopping:''};
const serviceName=info=>info?.voice?.service||'Gemini';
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

// Money. The text AI needs a yes when it is not a subscription tool; the voice needs one whatever the text AI is. The
// standing setting answers both. A yes counts only for what its words named: when more is asked, the tick goes.
function videoAsks(provider,voice){const standing=Boolean(state.settings?.preferences?.allow_paid_llm);return{text:!standing&&!SUBSCRIPTION_PROVIDERS.includes(provider),voice:!standing&&voice};}
const asksKey=(asks,provider,service,more='')=>JSON.stringify([asks.text&&provider,asks.voice&&service,more]);
const pieceYes=asks=>{const words=videoWords(),service=serviceName(video.info);return asks.voice?(asks.text?words.yesBoth:words.yesVoice)(service):words.yesText;};

// What this computer can do and whether a voice is set up. Asked again whenever the settings load and the start page opens.
async function loadVideoInfo(){const before=JSON.stringify(video.info);try{video.info=await json('/api/video');}catch{video.info=null;}
  if(!video.info?.available)video.format='off';
  if(JSON.stringify(video.info)!==before||!$('video-row').dataset.ready)paintVideo();$('video-row').dataset.ready='true';}
function paintVideo(){const words=videoWords();document.querySelectorAll('[data-vt]').forEach(item=>{item.textContent=words[item.dataset.vt];});document.querySelectorAll('[data-video-words]').forEach(item=>{item.lang=videoLanguage();});
  paintVideoRow();renderVoiceSettings();paintVideoPanel();if($('video-dialog').open)paintVideoDialog();}

// The start row. The choice is not a preference: it is sent beside them, and with Off nothing is sent at all.
const rowVoice=()=>video.format!=='off'&&Boolean(video.info?.voice?.ready)&&video.voice!==false;
const videoChoice=()=>video.format==='off'||!video.info?.available?null:{format:video.format,voice:rowVoice()};
function paintVideoRow(){const words=videoWords(),info=video.info,can=Boolean(info?.available),chosen=video.format!=='off',ready=Boolean(info?.voice?.ready),service=serviceName(info);
  document.querySelectorAll('[data-video-format]').forEach(button=>{button.setAttribute('aria-pressed',String(button.dataset.videoFormat===video.format));button.disabled=!can&&button.dataset.videoFormat!=='off';});
  $('video-voice').hidden=!chosen;
  document.querySelectorAll('[data-video-voice]').forEach(button=>{button.setAttribute('aria-pressed',String((button.dataset.videoVoice==='on')===rowVoice()));button.disabled=!ready&&button.dataset.videoVoice==='on';});
  const why=info===undefined||can?'':info===null?words.unavailable.unknown:words.unavailable[info.reason]||words.unavailable.other;
  $('video-row-hint').textContent=why||(!chosen?'':rowVoice()?words.rowVoice(service):ready?words.rowSilent:words.rowNoVoice);
  $('video-row-setup').hidden=!chosen||ready;$('video-row-note').hidden=!$('video-row-hint').textContent;
  const again=$('existing-video');if(again)again.hidden=!chosen;
  paidRow();paintEstimate();}
function chooseVideo(format){video.format=format;paintVideoRow();}
// The line of the yes on the start page. Without a video it is the line of today.
function videoConsent(provider){const words=videoWords(),service=serviceName(video.info),asks=videoAsks(provider,rowVoice()),chosen=video.format!=='off';
  const key=asksKey(asks,provider,service,chosen);
  if(chosen&&key!==video.rowKey)$('new-paid').checked=false;video.rowKey=key;
  $('new-paid-row').hidden=!asks.text&&!asks.voice;$('new-paid-row').lang=chosen?videoLanguage():'en';
  $('new-paid-text').textContent=asks.voice?(asks.text?words.rowYesBoth:words.rowYesVoice)(service):chosen?words.rowYesText:PAGE_YES;}
// The voice never goes out on a yes that was not given: the page stops before the request and shows the line.
function videoYesMissing(){if(!videoAsks($('new-provider').value,rowVoice()).voice||$('new-paid').checked)return false;formError(videoWords().approveFirst(serviceName(video.info)));$('new-paid').focus();return true;}
function videoRowDone(){video.format='off';video.voice=null;paintVideoRow();}

// The dialog for a finished piece. It reads the state of the piece first: a script that no longer fits can only be replaced.
async function providerOf(id){const page=[...state.library,...(state.recent||[])].find(item=>item.id===id);if(page?.provider)return page.provider;
  if(!video.providers[id])try{video.providers[id]=(await json(`/api/generations/${id}/details`)).provider;}catch{return'';}return video.providers[id];}
async function openVideoDialog({piece,format='',voice=null,rewrite=false,from='reader'}){
  if($('video-dialog').open)return;const words=videoWords();let status;
  try{status=await json(`/api/generations/${piece}/video`);}catch(error){notice(error.message,true);return;}
  const provider=await providerOf(piece);if($('video-dialog').open)return;
  video.info={available:status.available,reason:status.reason,browser:status.browser,voice:status.voice};
  if(!status.available){notice(words.unavailable[status.reason]||words.unavailable.other,true);return;}
  if(runs(status.job)){notice(words.errors.running(),true);return;}
  const missing=['upright','wide'].find(name=>!status.videos[name]);
  video.dialog={piece,from,provider,saved:status.videos,outdated:status.script_outdated,rewrite:rewrite||status.script_outdated,key:'',sending:false};
  checkRadio('video-format',format||missing||'upright');checkRadio('video-voice',status.voice.ready&&voice!==false?'on':'off');
  $('video-dialog-paid').checked=false;$('video-dialog-error').hidden=true;paintVideoDialog();$('video-dialog').showModal();document.querySelector('input[name="video-format"]:checked').focus();}
function paintVideoDialog(){const dialog=video.dialog,words=videoWords(),service=serviceName(video.info),ready=Boolean(video.info?.voice?.ready);if(!dialog)return;
  if(!ready)checkRadio('video-voice','off');document.querySelector('input[name="video-voice"][value="on"]').disabled=!ready;
  const voice=radioValue('video-voice')==='on',asks=videoAsks(dialog.provider,voice),key=asksKey(asks,dialog.provider,service);
  $('video-dialog-title').textContent=dialog.rewrite?words.rewrite:words.make;$('video-dialog-lede').textContent=dialog.rewrite?words.rewriteLede:words.makeLede;
  $('video-dialog-warn').hidden=!dialog.rewrite;$('video-dialog-warn').textContent=dialog.rewrite?`${dialog.outdated?`${words.outdatedWarn} `:''}${words.rewriteWarn}`:'';
  $('video-voice-on-hint').textContent=words.voiceOnHint(service);$('video-dialog-setup').hidden=ready;
  $('video-dialog-note').hidden=dialog.rewrite||!dialog.saved[radioValue('video-format')];
  if(key!==dialog.key)$('video-dialog-paid').checked=false;dialog.key=key;
  $('video-dialog-paid-row').hidden=!asks.text&&!asks.voice;$('video-dialog-paid-text').textContent=pieceYes(asks);
  $('video-dialog-go').disabled=dialog.sending;$('video-dialog-go-text').textContent=dialog.rewrite?words.rewriteGo:words.create;}
// One request for a video. The answer is the job, which the lists take at once.
async function askVideo(piece,body){const {job}=await json(`/api/generations/${piece}/video`,{method:'POST',body:JSON.stringify({rewrite:false,...body})});state.jobs=[job,...state.jobs.filter(item=>item.id!==job.id)];return job;}
const videoProblem=error=>error.code||error.status===409?videoError(error.code||(videoLanguage()==='vi'?'ai_unavailable':''),error.message):error.message;
async function submitVideo(){const dialog=video.dialog,words=videoWords(),error=$('video-dialog-error');if(!dialog||dialog.sending)return;
  const voice=radioValue('video-voice')==='on',asks=videoAsks(dialog.provider,voice),yes=(asks.text||asks.voice)&&$('video-dialog-paid').checked;
  const say=text=>{error.textContent=text;error.hidden=false;};
  if((asks.text||asks.voice)&&!yes){say(asks.voice?words.yesFirstVoice(serviceName(video.info)):words.yesFirst);$('video-dialog-paid').focus();return;}
  dialog.sending=true;error.hidden=true;paintVideoDialog();
  try{const job=await askVideo(dialog.piece,{format:radioValue('video-format'),voice,paid_usage_approved:yes,rewrite:dialog.rewrite});$('video-dialog').close();
    if(dialog.from==='start'){state.selectedJob=job.id;videoRowDone();$('existing-result').hidden=true;await refreshJobs();setView('jobs');}else if(state.readerId===dialog.piece){video.open.set(dialog.piece,true);await loadPieceVideo();$('video-panel').focus();}}
  catch(problem){say(videoProblem(problem));if(problem.code&&state.readerId===dialog.piece)loadPieceVideo();}
  finally{dialog.sending=false;if($('video-dialog').open)paintVideoDialog();}}

function paintVideoPanel(){}

// Settings: the Voice section. Its key goes the way of the other service keys (the form with its provider id); the words are
// set here, and the key is never shown.
function renderVoiceSettings(){if(!state.settings)return;const words=videoWords(),service=serviceName(video.info),key=state.settings.credentials?.[VOICE_KEY]||{},set=Boolean(key.configured);
  $('voice-key-label').textContent=words.keyLabel(service);$(`${VOICE_KEY}-status`).textContent=set?words.keySet:words.keyNone;$(`${VOICE_KEY}-status`).classList.toggle('ok',set);
  $(`${VOICE_KEY}-key`).placeholder=set?words.keyReplacePlaceholder:words.keyPlaceholder;$('voice-key-save').textContent=set?words.replaceKey:words.saveKey;$('voice-key-remove').hidden=!set||key.source==='environment';
  $('voice-sent').textContent=words.sent(service);$('voice-charge').textContent=(state.settings.preferences.allow_paid_llm?words.chargeStanding:words.charge)(service);}

function bindVideo(){
  $('video-row').addEventListener('click',event=>{const button=event.target.closest('button');if(!button)return;if(button.dataset.videoFormat)chooseVideo(button.dataset.videoFormat);else if(button.dataset.videoVoice){video.voice=button.dataset.videoVoice==='on';paintVideoRow();}});
  $('video-dialog-form').addEventListener('submit',event=>{event.preventDefault();submitVideo();});
  $('video-dialog-form').addEventListener('change',paintVideoDialog);
  $('video-dialog-cancel').addEventListener('click',()=>$('video-dialog').close());
  $('video-dialog-setup').querySelector('a').addEventListener('click',()=>$('video-dialog').close());
}
