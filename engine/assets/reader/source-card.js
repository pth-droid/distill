// Y3r (F1): the source card shows the video's length, so the reading page drops its own
// "Source span" item and shows one length only. Added only to a page whose card has a length.
(function () {
  const meta = document.getElementById('source-meta');
  if (!meta) return;
  for (const item of [...meta.children]) {
    if (item.textContent.startsWith('Source span: ') || item.textContent.startsWith('Thời lượng nguồn: ')) item.remove();
  }
})();
