static inline const char *lg_net_reason(int64_t s) {
    switch (s) {
        case 200: return "OK";
        case 201: return "Created";
        case 204: return "No Content";
        case 301: return "Moved Permanently";
        case 302: return "Found";
        case 400: return "Bad Request";
        case 401: return "Unauthorized";
        case 403: return "Forbidden";
        case 404: return "Not Found";
        case 405: return "Method Not Allowed";
        case 409: return "Conflict";
        case 500: return "Internal Server Error";
        default: return "Status";
    }
}

static inline bool lg_net_send_all(int fd, const char *p, size_t n) {
    while (n > 0) {
        ssize_t k = send(fd, p, n, MSG_NOSIGNAL);
        if (k < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        p += k;
        n -= (size_t)k;
    }
    return true;
}

static inline bool lg_net_respond_with(lg_Conn c, int64_t status, lg_str ctype, lg_str body, lg_Error *err) {
    if (status < 100 || status > 599) {
        *err = lg_err_lit("codigo de estado invalido");
        return false;
    }
    for (int64_t i = 0; i < ctype.len; i++) {
        if (ctype.ptr[i] == '\r' || ctype.ptr[i] == '\n' || ctype.ptr[i] == 0) {
            *err = lg_err_lit("Content-Type invalido (contiene saltos de linea)");
            return false;
        }
    }
    char head[512];
    int hn = snprintf(head, sizeof head,
                      "HTTP/1.1 %d %s\r\nContent-Type: %.*s\r\nContent-Length: %lld\r\nConnection: close\r\n\r\n",
                      (int)status, lg_net_reason(status), (int)ctype.len, ctype.ptr, (long long)body.len);
    if (hn < 0 || (size_t)hn >= sizeof head) {
        *err = lg_err_lit("Content-Type demasiado largo");
        return false;
    }
    if (!lg_net_send_all(c.fd, head, (size_t)hn) ||
        (body.len > 0 && !lg_net_send_all(c.fd, body.ptr, (size_t)body.len))) {
        *err = lg_err_errno("send");
        return false;
    }
    return true;
}

static inline bool lg_net_respond(lg_Conn c, int64_t status, lg_str body, lg_Error *err) {
    return lg_net_respond_with(c, status, lg_lit("text/plain; charset=utf-8", 25), body, err);
}


