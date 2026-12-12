package org.myfastingapp.app.domain

import kotlin.contracts.ExperimentalContracts
import kotlin.contracts.contract

/**
 * An error whose words were written for the person using the app ("Start time cannot be in the future.", "Can't reach
 * the home server."), as against a bug, a corrupt file or a library's message ("Unsupported backup schema: 2", an HTTP
 * status, a database exception). Only these reach the screen as they are; anything else is replaced by a plain line
 * for what was being done ([userMessage]), and its own text stays in the log.
 *
 * The two classes keep the exception type the code already threw (a bad argument, a bad state), so callers and tests
 * that catch those still do.
 */
interface UserFacing

class UserArgumentError(message: String) : IllegalArgumentException(message), UserFacing

class UserStateError(message: String) : IllegalStateException(message), UserFacing

@OptIn(ExperimentalContracts::class)
internal inline fun userRequire(value: Boolean, message: () -> String) {
    contract { returns() implies value }
    if (!value) throw UserArgumentError(message())
}

@OptIn(ExperimentalContracts::class)
internal inline fun userCheck(value: Boolean, message: () -> String) {
    contract { returns() implies value }
    if (!value) throw UserStateError(message())
}

/** This error's own words if they're meant for the person, else [fallback]: "Could not end fast." */
fun Throwable.userMessage(fallback: String): String = if (this is UserFacing) message ?: fallback else fallback
