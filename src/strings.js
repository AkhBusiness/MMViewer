// The app's text. The English text is the key, so a missing translation still shows something.
const ARABIC = {
  'Open a file': 'فتح ملف',
  'or drop a file here': 'أو أسقط ملفًا هنا',
  'Open': 'فتح',
  'Play': 'تشغيل',
  'Pause': 'إيقاف مؤقت',
  'Place in the file': 'الموضع في الملف',
  'Sound on': 'تشغيل الصوت',
  'Sound off': 'كتم الصوت',
  'Volume': 'مستوى الصوت',
  'Full screen': 'ملء الشاشة',
  'Leave full screen': 'الخروج من ملء الشاشة',
  'Settings': 'الإعدادات',
  'Language': 'اللغة',
  'Theme': 'المظهر',
  'Same as Windows': 'مثل Windows',
  'Light': 'فاتح',
  'Dark': 'داكن',
  'Version': 'الإصدار',
  'Close': 'إغلاق',
  'Speed': 'السرعة',
  'Normal speed': 'السرعة العادية',
  'Jump to a time': 'الانتقال إلى وقت',
  'Jump': 'انتقال',
  'Cancel': 'إلغاء',
  'Write a time like 1:23:45 or 12:30.': 'اكتب وقتًا مثل 1:23:45 أو 12:30.',
  'The file is shorter than that.': 'الملف أقصر من ذلك.',
  'Shortcuts': 'الاختصارات',
  'Play or pause': 'تشغيل أو إيقاف مؤقت',
  'Back or forward 5 seconds': 'رجوع أو تقدم 5 ثوانٍ',
  'Back or forward 30 seconds': 'رجوع أو تقدم 30 ثانية',
  'Sound on or off': 'تشغيل الصوت أو كتمه',
  'Faster or slower': 'أسرع أو أبطأ',
  'One picture forward or back': 'صورة واحدة للأمام أو للخلف',
  'Leave full screen, close a menu': 'الخروج من ملء الشاشة، إغلاق القائمة',
  'Menu': 'القائمة',
  'This list': 'هذه القائمة',
  'Space': 'المسافة',
  'Mouse wheel': 'عجلة الفأرة',
  'Double-click': 'نقر مزدوج',
  'Right-click': 'نقر يمين',
  'or': 'أو',
  'Video and audio': 'فيديو وصوت',
  'Video': 'فيديو',
  'Audio': 'صوت',
  'All files': 'كل الملفات',
  'This file could not be played.': 'تعذر تشغيل هذا الملف.',
  'A part of MMViewer is missing. Install it again.': 'جزء من MMViewer مفقود. أعد تثبيته.'
}

let language = 'en'
const t = (text) => (language === 'ar' && ARABIC[text]) || text

function translatePage() {
  document.documentElement.lang = language
  document.documentElement.dir = language === 'ar' ? 'rtl' : 'ltr'
  for (const el of document.querySelectorAll('[data-t]')) el.textContent = t((el.dataset.t ||= el.textContent))
}
