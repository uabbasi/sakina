package io.abbasi.daybook.mood

import io.abbasi.daybook.shared.resources.Res
import io.abbasi.daybook.shared.resources.allDrawableResources
import org.jetbrains.compose.resources.DrawableResource

/**
 * The drawing for an activity's icon key (a Material Symbols name such as "menu_book"), or null for a monogram: an
 * empty key, or one this build has no drawing for. The drawings are composeResources/drawable/icon_<key>.xml, written
 * by tools/icons.py from the chosen icon family; black shapes are meant to be tinted. Their license is in
 * composeResources/files/icon-notice.txt, for the app's notices.
 */
fun activityIcon(key: String): DrawableResource? = if (key.isEmpty()) null else Res.allDrawableResources["icon_$key"]
